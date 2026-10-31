//! Vellum's folder (`.vellum-fe` in the home folder) brought into Hydra's
//! data folder: what both front ends' `.vellum import` does with files
//! alone. The keys and the highlights are each front end's own import and
//! Hydra's `.trigger import`; here are the rest:
//!
//! - **Terminal layouts.** Vellum's layout files are the terminal's own
//!   format, so each is taken as it is: a character's
//!   (`profiles/<name>/layout.toml`) becomes its terminal layout, or, when
//!   it has one already, a layout kept by the name `vellum-<name>`; each of
//!   `layouts/*.toml` a layout kept by its name, never over one kept so.
//! - **Hotbars and the controller.** Vellum's `global/hotbars.toml` and
//!   `global/controller.toml` are Hydra's format: each becomes every
//!   character's when Hydra has none.
//! - **History.** A character's `profiles/<name>/history.txt` goes before
//!   what it has sent in Hydra, its lines oldest first, as Hydra keeps
//!   them. A character in play is passed by: its screen writes its history
//!   from what it holds.
//!
//! A profile is a character's by its name, on whichever game the character
//! plays; one of a character Hydra does not know is named, not imported.

use std::path::{Path, PathBuf};

/// The folder Vellum keeps everything in, in the home folder.
pub const FOLDER: &str = ".vellum-fe";

/// A character Hydra knows: its game's code and its name.
pub type Known = (String, String);

/// The folder to import from: `given`, or Vellum's in the home folder.
#[must_use]
pub fn folder(given: Option<&str>) -> Option<PathBuf> {
    let given = given
        .map(|given| given.trim().trim_matches('"'))
        .filter(|given| !given.is_empty());
    if let Some(given) = given {
        return Some(PathBuf::from(given));
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|home| PathBuf::from(home).join(FOLDER))
}

/// Each profile of Vellum's in `folder`: its character's name and its
/// folder, by name.
#[must_use]
pub fn profiles(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(folder.join("profiles"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            (name != "default").then_some((name, path))
        })
        .collect();
    found.sort();
    found
}

/// The characters of `known` a profile named `name` is: by name, on any
/// game.
#[must_use]
pub fn theirs<'a>(name: &str, known: &'a [Known]) -> Vec<&'a Known> {
    known
        .iter()
        .filter(|(_, character)| character.eq_ignore_ascii_case(name))
        .collect()
}

/// The files of Vellum's `folder` brought into Hydra's `data` folder for
/// the characters `known`, `playing` passed by for their history: what was
/// done, a line at a time.
#[must_use]
pub fn import(folder: &Path, data: &Path, known: &[Known], playing: &[Known]) -> Vec<String> {
    let mut lines = Vec::new();
    lines.extend(shared(folder, data));
    lines.extend(named_layouts(folder, data));
    let mut strangers = Vec::new();
    for (name, profile) in profiles(folder) {
        let theirs = theirs(&name, known);
        if theirs.is_empty() {
            strangers.push(name);
            continue;
        }
        for (game, character) in theirs {
            let instance = hydra_net::instance(game);
            lines.extend(own_layout(&profile, data, (instance, character)));
            let in_play = playing
                .iter()
                .any(|(_, name)| name.eq_ignore_ascii_case(character));
            lines.extend(history(&profile, data, (instance, character), in_play));
        }
    }
    if !strangers.is_empty() {
        lines.push(format!(
            "Profiles of characters Hydra does not know, so not imported: {}.",
            strangers.join(", ")
        ));
    }
    lines
}

/// `from` copied to `to` when `to` is not there: what was done.
fn copy_new(from: &Path, to: &Path, what: &str) -> Option<String> {
    if !from.is_file() {
        return None;
    }
    if to.exists() {
        return Some(format!(
            "{what}: Hydra has its own already ({}), so Vellum's is left out.",
            to.display()
        ));
    }
    if let Some(parent) = to.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    Some(match std::fs::copy(from, to) {
        Ok(_) => format!("{what}: Vellum's, every character's now."),
        Err(why) => format!("{what}: {} could not be copied: {why}", from.display()),
    })
}

/// Vellum's hotbars and controller, every character's when Hydra has none.
fn shared(folder: &Path, data: &Path) -> Vec<String> {
    let global = folder.join("global");
    let mut said: Vec<String> = [
        copy_new(
            &global.join("hotbars.toml"),
            &data.join(hydra_ui::hotbar::FILE),
            "Hotbars",
        ),
        copy_new(
            &global.join("controller.toml"),
            &data.join(crate::pad::FILE),
            "Controller",
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    // Vellum's buttons, each its own: made macros, as Hydra keeps them.
    said.extend(crate::hotbars::adopt_files(data));
    said
}

/// The terminal's folder of layouts kept by name, in `data`.
fn named_dir(data: &Path) -> PathBuf {
    data.join("layouts").join("tui")
}

/// A layout's name as its file is named: lower case, letters, digits and
/// dashes.
fn named_file(data: &Path, name: &str) -> PathBuf {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    named_dir(data).join(format!("{clean}.toml"))
}

/// Each of Vellum's `layouts/*.toml` a terminal layout kept by its name.
fn named_layouts(folder: &Path, data: &Path) -> Vec<String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder.join("layouts"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    files.sort();
    let (mut taken, mut kept) = (Vec::new(), Vec::new());
    for file in files {
        let Some(name) = file
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
        else {
            continue;
        };
        let to = named_file(data, &name);
        if to.exists() {
            kept.push(name);
            continue;
        }
        let _ = std::fs::create_dir_all(named_dir(data));
        if std::fs::copy(&file, &to).is_ok() {
            taken.push(name);
        }
    }
    let mut lines = Vec::new();
    if !taken.is_empty() {
        lines.push(format!(
            "Terminal layouts kept by name, for .loadlayout: {}.",
            taken.join(", ")
        ));
    }
    if !kept.is_empty() {
        lines.push(format!(
            "Terminal layouts of these names are Hydra's already, so left out: {}.",
            kept.join(", ")
        ));
    }
    lines
}

/// A character's Vellum layout its terminal layout, or, when it has one,
/// kept as `vellum-<name>`.
fn own_layout(profile: &Path, data: &Path, (instance, name): (Option<&str>, &str)) -> Vec<String> {
    let from = profile.join("layout.toml");
    if !from.is_file() {
        return Vec::new();
    }
    let own = crate::kept::file(&data.join("layouts"), instance, name).with_extension("tui.toml");
    let (to, said) = if own.exists() {
        let kept = format!("vellum-{name}");
        (
            named_file(data, &kept),
            format!("{name}'s Vellum layout: kept as {kept}, as {name} has a terminal layout."),
        )
    } else {
        (
            own,
            format!("{name}'s Vellum layout: its terminal layout now."),
        )
    };
    if let Some(parent) = to.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    vec![match std::fs::copy(&from, &to) {
        Ok(_) => said,
        Err(why) => format!("{name}'s Vellum layout could not be copied: {why}"),
    }]
}

/// A character's Vellum history before its own, unless it is `in_play`.
fn history(
    profile: &Path,
    data: &Path,
    (instance, name): (Option<&str>, &str),
    in_play: bool,
) -> Vec<String> {
    let Ok(theirs) = std::fs::read_to_string(profile.join("history.txt")) else {
        return Vec::new();
    };
    if in_play {
        return vec![format!(
            "{name}'s Vellum history: left out, as {name} is in play; import again when not."
        )];
    }
    let dir = data.join("layouts");
    let file = crate::history::file(&dir, instance, name);
    let own = std::fs::read_to_string(&file).unwrap_or_default();
    if own.lines().count() > 0
        && theirs
            .lines()
            .all(|line| own.lines().any(|kept| kept == line))
    {
        return vec![format!("{name}'s Vellum history: in Hydra's already.")];
    }
    let mut text: String = theirs
        .lines()
        .chain(own.lines())
        .filter(|line| !line.trim().is_empty())
        .fold(String::new(), |mut text, line| {
            text.push_str(line);
            text.push('\n');
            text
        });
    if text.is_empty() {
        text.push('\n');
    }
    let _ = std::fs::create_dir_all(&dir);
    vec![match std::fs::write(&file, text) {
        Ok(()) => format!(
            "{name}'s Vellum history: {} lines, before Hydra's.",
            theirs.lines().count()
        ),
        Err(why) => format!("{name}'s Vellum history could not be written: {why}"),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of a test's own.
    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-vellum-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Vellum's folder with a profile for a character Hydra knows and one
    /// it does not, a layout kept by name, and hotbars.
    fn vellum(root: &Path) -> PathBuf {
        let folder = root.join(FOLDER);
        let write = |path: &str, text: &str| {
            let path = folder.join(path);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
            std::fs::write(path, text).expect("written");
        };
        write("profiles/Nisugi/layout.toml", "terminal_width = 120\n");
        write("profiles/Nisugi/history.txt", "look\nexp\n");
        write("profiles/Stranger/layout.toml", "terminal_width = 80\n");
        write("layouts/hunting.toml", "terminal_width = 100\n");
        write("global/hotbars.toml", "[[bars]]\n");
        folder
    }

    /// Everything a known character's is taken; a stranger's is named;
    /// what Hydra has is never written over.
    #[test]
    fn vellums_folder_is_brought_in() {
        let root = dir("folder");
        let folder = vellum(&root);
        let data = root.join("data");
        let known = vec![("GS3".to_owned(), "Nisugi".to_owned())];
        let lines = import(&folder, &data, &known, &[]);
        let layouts = data.join("layouts");
        let own = crate::kept::file(&layouts, hydra_net::instance("GS3"), "Nisugi")
            .with_extension("tui.toml");
        assert!(own.is_file(), "{lines:?}");
        assert!(named_dir(&data).join("hunting.toml").is_file());
        assert!(data.join(hydra_ui::hotbar::FILE).is_file());
        let history = crate::history::file(&layouts, hydra_net::instance("GS3"), "Nisugi");
        assert_eq!(
            std::fs::read_to_string(&history).expect("read"),
            "look\nexp\n"
        );
        assert!(
            lines.iter().any(|line| line.contains("Stranger")),
            "{lines:?}"
        );
        // Again: the layout is Hydra's now, so Vellum's is kept by name;
        // the history is in already.
        let again = import(&folder, &data, &known, &[]);
        assert!(
            named_dir(&data).join("vellum-nisugi.toml").is_file(),
            "{again:?}"
        );
        assert!(again.iter().any(|line| line.contains("in Hydra's already")));
        assert_eq!(
            std::fs::read_to_string(&history).expect("read"),
            "look\nexp\n"
        );
        // In play, the history is passed by.
        let playing = import(&folder, &data, &known, &known);
        assert!(playing.iter().any(|line| line.contains("in play")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
