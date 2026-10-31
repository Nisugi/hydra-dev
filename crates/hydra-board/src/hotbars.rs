//! A character's hotbars as its files have them, and what a button sends:
//! for the web page, and for `.hotbar` in every frontend.

use std::path::{Path, PathBuf};

use hydra_ui::condition::World;
use hydra_ui::hotbar::{Bar, FILE, HotbarFile};
use hydra_ui::macros::{MacroFile, Runs};

/// What `.hotbar` says when it is not given a bar and a button.
pub const HELP: &str = "hotbar <bar> <button>: press a hotbar's button, by the macro it \
                        holds: it sends what a click would.";

/// Whether `rest`, after `macro`, names a macro to run, rather than one of
/// the words the command line answers itself (`hydra-table`'s `.macro`).
#[must_use]
pub fn is_macro_run(rest: &str) -> bool {
    let first = rest.split_whitespace().next().unwrap_or_default();
    !first.is_empty()
        && !["help", "list", "show", "alias"].contains(&first.to_ascii_lowercase().as_str())
}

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

/// Every hotbars file in `data`, everyone's and each character's, whose
/// buttons are not yet only places for macros, made so: each button of its
/// own kept as a macro in the macros file beside it
/// ([`hydra_ui::macros::adopt`]). The two files as they were are kept
/// first, beside them, ending `.before-macros`. What was done, a line a
/// file.
#[must_use]
pub fn adopt_files(data: &Path) -> Vec<String> {
    let mut pairs = vec![(data.join(FILE), data.join(hydra_ui::macros::FILE))];
    if let Ok(entries) = std::fs::read_dir(data.join("layouts")) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            if let Some(stem) = name
                .as_deref()
                .and_then(|name| name.strip_suffix(".hotbars.toml"))
            {
                let macros = path.with_file_name(format!("{stem}.macros.toml"));
                pairs.push((path, macros));
            }
        }
    }
    pairs
        .into_iter()
        .filter_map(|(bars, macros)| adopt_pair(&bars, &macros))
        .collect()
}

/// [`adopt_files`] for the bars at `bars` and the macros at `macros`: what
/// was done, or why not; none when there was nothing to do.
fn adopt_pair(bars: &Path, macros: &Path) -> Option<String> {
    let shown = bars.display();
    let mut file = HotbarFile::load(bars).ok()?;
    if !hydra_ui::macros::unadopted(&file) {
        return None;
    }
    let mut kept = match MacroFile::load(macros) {
        Ok(kept) => kept,
        Err(why) => return Some(format!("{shown}: its buttons left as they are: {why}")),
    };
    let dir = bars.parent().unwrap_or(Path::new("."));
    let before = |path: &Path| {
        let mut name = path.as_os_str().to_owned();
        name.push(".before-macros");
        PathBuf::from(name)
    };
    for path in [bars, macros] {
        if path.exists()
            && let Err(why) = std::fs::copy(path, before(path))
        {
            return Some(format!(
                "{shown}: its buttons left as they are: {} could not be kept: {why}",
                path.display()
            ));
        }
    }
    let made = hydra_ui::macros::adopt(&mut file, &mut kept);
    let written = hydra_session::store::save_bytes(dir, macros, kept.to_toml().as_bytes())
        .and_then(|()| hydra_session::store::save_bytes(dir, bars, file.to_toml().as_bytes()));
    Some(match written {
        Ok(()) => format!(
            "{shown}: its buttons are macros' places now, {made} macro(s) made in {}; both files as they were end .before-macros.",
            macros.display()
        ),
        Err(why) => format!("{shown}: its buttons could not be made macros: {why}"),
    })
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

/// `bar` put in `file` in place of the bar named `replacing`, or of the
/// bar of its own name, or after the rest; its name trimmed.
///
/// # Errors
///
/// It has no name, or another bar has it, whatever the case: a bar is
/// pressed by its name, case aside.
pub fn put_bar(file: &mut HotbarFile, mut bar: Bar, replacing: Option<&str>) -> Result<(), String> {
    let end = bar.name.trim_end().len();
    bar.name.truncate(end);
    let start = bar.name.len() - bar.name.trim_start().len();
    bar.name.drain(..start);
    if bar.name.is_empty() {
        return Err("Give the bar a name.".to_owned());
    }
    let place = file
        .bars
        .iter()
        .position(|had| had.name == replacing.unwrap_or(&bar.name));
    if let Some(other) = file
        .bars
        .iter()
        .position(|had| had.name.eq_ignore_ascii_case(&bar.name))
        && Some(other) != place
    {
        return Err(format!(
            "There is a hotbar {} already.",
            file.bars[other].name
        ));
    }
    match place {
        Some(place) => file.bars[place] = bar,
        None => file.bars.push(bar),
    }
    Ok(())
}

/// The bar named `name` taken out of `file`: whether it was there.
pub fn take_bar(file: &mut HotbarFile, name: &str) -> bool {
    let before = file.bars.len();
    file.bars.retain(|bar| bar.name != name);
    file.bars.len() != before
}

/// `bar` kept in the hotbars file at `path` as [`put_bar`] puts it, with
/// the next batch of saves (`crate::store`): made to the file as it then
/// stands, read and written whole, so what it says that Hydra does not
/// read is kept and its comments are not. A change refused then is the
/// store's to tell; [`put_bar`] on the bars as last read says so first.
pub fn save_bar(path: &Path, bar: &Bar, replacing: Option<&str>) {
    let (bar, replacing) = (bar.clone(), replacing.map(str::to_owned));
    edit_bars(path, move |file| put_bar(file, bar, replacing.as_deref()));
}

/// The bar named `name` taken out of the hotbars file at `path`, with the
/// next batch of saves.
pub fn remove_bar(path: &Path, name: &str) {
    let name = name.to_owned();
    edit_bars(path, move |file| {
        take_bar(file, &name);
        Ok(())
    });
}

/// `change` made to the hotbars file at `path` with the next batch of
/// saves, the file read and written whole.
fn edit_bars(
    path: &Path,
    change: impl FnOnce(&mut HotbarFile) -> Result<(), String> + Send + 'static,
) {
    let dir = path.parent().unwrap_or_else(|| Path::new(".")).to_owned();
    crate::store::edit(
        &dir,
        path,
        Box::new(move |text: &str| {
            let mut file = HotbarFile::parse(text)?;
            change(&mut file)?;
            Ok(file.to_toml())
        }),
    );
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
#[must_use]
pub fn presses_another(command: &str, symbol: char) -> bool {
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

    /// Everyone's bars and a character's are made macros' places, each
    /// into the macros file beside it, the files as they were kept; done,
    /// a second look does nothing.
    #[test]
    fn the_files_buttons_are_made_macros_once() {
        let dir = std::env::temp_dir().join(format!("hydra-board-adopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("layouts")).unwrap();
        let bars = "[[bars]]\nname = 'combat'\n\
                    [[bars.buttons]]\nid = 'hide'\nlabel = 'Hide'\ncommand = 'hide'\n";
        std::fs::write(dir.join(FILE), bars).unwrap();
        let own = dir.join("layouts").join("prime_ashryn.hotbars.toml");
        std::fs::write(&own, bars).unwrap();
        let said = adopt_files(&dir);
        assert_eq!(said.len(), 2, "{said:?}");
        let every = MacroFile::load(&dir.join(hydra_ui::macros::FILE)).unwrap();
        assert_eq!(
            every.named("Hide").map(|made| made.chain.as_str()),
            Some("hide")
        );
        let mine = MacroFile::load(&dir.join("layouts").join("prime_ashryn.macros.toml")).unwrap();
        assert!(mine.named("Hide").is_some());
        let bar = &HotbarFile::load(&own).unwrap().bars[0];
        assert_eq!(bar.buttons[0].macro_name.as_deref(), Some("Hide"));
        assert_eq!(
            std::fs::read_to_string(dir.join(format!("{FILE}.before-macros"))).unwrap(),
            bars
        );
        assert!(adopt_files(&dir).is_empty(), "done once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A bar saved goes in place of the one it was, renamed, what the file
    /// says that Hydra does not read kept; a new one after the rest; one
    /// taken away is gone; a name another bar has is refused.
    #[test]
    fn a_bar_is_saved_in_place_added_and_taken_away() {
        let dir = std::env::temp_dir().join(format!("hydra-board-hotbars-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE);
        std::fs::write(
            &path,
            "[[bars]]\nname = 'combat'\nshape = 'round'\n\
             [[bars.buttons]]\nid = 'hide'\nlabel = 'Hide'\ncommand = 'hide'\n\
             [[bars]]\nname = 'travel'\n",
        )
        .unwrap();
        let names = |file: &HotbarFile| -> Vec<String> {
            file.bars.iter().map(|bar| bar.name.clone()).collect()
        };
        let mut bar = HotbarFile::load(&path).unwrap().bars[0].clone();
        bar.name = " fight ".to_owned();
        bar.buttons[0].command = "hide\rstalk".to_owned();
        save_bar(&path, &bar, Some("combat"));
        let file = HotbarFile::load(&path).unwrap();
        assert_eq!(names(&file), ["fight", "travel"], "in its place");
        assert_eq!(file.bars[0].buttons[0].command, "hide\rstalk");
        assert!(
            file.bars[0].rest.contains_key("shape"),
            "what Hydra does not read kept"
        );
        let new = Bar {
            name: "new".to_owned(),
            ..Bar::default()
        };
        save_bar(&path, &new, None);
        assert_eq!(
            names(&HotbarFile::load(&path).unwrap()),
            ["fight", "travel", "new"]
        );
        let mut taken = HotbarFile::load(&path).unwrap();
        let clash = Bar {
            name: "TRAVEL".to_owned(),
            ..Bar::default()
        };
        assert!(
            put_bar(&mut taken, clash, Some("new")).is_err(),
            "a name taken"
        );
        assert!(
            put_bar(&mut taken, Bar::default(), None).is_err(),
            "no name"
        );
        remove_bar(&path, "travel");
        assert_eq!(names(&HotbarFile::load(&path).unwrap()), ["fight", "new"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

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
