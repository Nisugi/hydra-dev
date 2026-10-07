//! Where a play window's layout is kept, and reading and writing it: a file
//! per character, by game and name.

use std::path::{Path, PathBuf};

use super::{Layout, VERSION};

impl Layout {
    /// `character`'s saved layout on `instance` in `dir`: by game and name,
    /// so a character on Prime and one of the same name on Shattered each
    /// keep their own. One saved under the name alone,
    /// as layouts were kept before, is taken as the first. `None` when there
    /// is none, or it cannot be read, when a fitted one does.
    pub(crate) fn load(dir: &Path, instance: Option<&str>, character: &str) -> Option<Self> {
        let read = |path: PathBuf| {
            let text = std::fs::read_to_string(path).ok()?;
            serde_json::from_str::<Self>(&text)
                .ok()
                .filter(|layout| layout.version == VERSION)
        };
        read(file(dir, instance, character))
            .or_else(|| instance.and_then(|_| read(file(dir, None, character))))
    }

    /// Save this as `character`'s layout on `instance` in `dir`. **A file
    /// already there that [`Layout::load`] could not read is kept**, beside
    /// it as `.unread`: a hand edit that broke it, or a later build's
    /// layout, would otherwise be fitted over and then written over by the
    /// first window dragged. The keys' writer refuses such a
    /// file; a layout is saved on every drag, so this one steps round it.
    ///
    /// # Errors
    ///
    /// The folder could not be made or the file written, or an unread file
    /// could not be kept: one kept earlier is still there.
    #[cfg(test)]
    pub(crate) fn save(
        &self,
        dir: &Path,
        instance: Option<&str>,
        character: &str,
    ) -> std::io::Result<()> {
        let path = file(dir, instance, character);
        keep_unread(&path, Self::reads)?;
        crate::store::save_json(dir, &path, self)
    }

    /// Kept under the character's name soon, off the window's thread, by
    /// `later`, as [`Self::save`] keeps it.
    pub(crate) fn save_later(
        &self,
        later: &mut crate::store::Later,
        dir: &Path,
        (instance, character): (Option<&str>, &str),
    ) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let path = file(dir, instance, character);
            later.write_keeping_unread(dir, path, text.into_bytes(), Self::reads);
        }
    }

    /// Whether `text` reads as a layout this build keeps.
    fn reads(text: &str) -> bool {
        serde_json::from_str::<Layout>(text).is_ok_and(|kept| kept.version == VERSION)
    }

    /// The layout saved as `name` in `dir`'s `named` folder, for any
    /// character to take (`.loadlayout`); `None` when there is none, or it
    /// cannot be read.
    pub(crate) fn load_named(dir: &Path, name: &str) -> Option<Self> {
        let text = std::fs::read_to_string(named_file(dir, name)?).ok()?;
        serde_json::from_str::<Self>(&text)
            .ok()
            .filter(|layout| layout.version == VERSION)
    }

    /// Save this as `name` in `dir`'s `named` folder, written at once
    /// (`.savelayout`): the file's path.
    ///
    /// # Errors
    ///
    /// The name is not one a file can have, or the file could not be
    /// written.
    pub(crate) fn save_named(&self, dir: &Path, name: &str) -> Result<PathBuf, String> {
        let path = named_file(dir, name)
            .ok_or_else(|| format!("`{name}` is not a name a layout can be saved as."))?;
        let folder = dir.join(NAMED);
        std::fs::create_dir_all(&folder).map_err(|why| why.to_string())?;
        hydra_session::store::save_json(&folder, &path, self).map_err(|why| why.to_string())?;
        Ok(path)
    }
}

/// The names of the layouts saved in `dir`'s `named` folder, sorted.
pub(crate) fn named_layouts(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.join(NAMED))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|x| x == "json"))
                .filter_map(|path| {
                    path.file_stem()
                        .map(|stem| stem.to_string_lossy().into_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The folder of `dir` where whole layouts are kept by name.
const NAMED: &str = "named";

/// Where the layout `name` is kept in `dir`; `None` when `name` is not a
/// file's name: letters, digits, `-`, `_` and spaces, nothing else.
fn named_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim();
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '));
    plain.then(|| dir.join(NAMED).join(format!("{name}.json")))
}

/// The file at `path` moved beside itself when it is there and does not
/// read as this build's: the layout's, the preset library's and the tracked
/// effects'.
pub(crate) fn keep_unread(path: &Path, reads: impl Fn(&str) -> bool) -> std::io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(why) => return Err(why),
    };
    if reads(&text) {
        return Ok(());
    }
    let aside = unread(path);
    if aside.exists() {
        return Err(std::io::Error::other(format!(
            "{} cannot be read, and neither could the one kept as {}: move one away",
            path.display(),
            aside.display()
        )));
    }
    std::fs::rename(path, aside)
}

/// Where a layout that could not be read is kept: `prime_nisugi.json.unread`.
pub(crate) fn unread(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".unread");
    PathBuf::from(name)
}

/// `character`'s layout file on `instance`, `prime_nisugi.json`, or under
/// its name alone with no instance: each in lower case, letters and digits
/// only, so the same character is one file on every filesystem (the
/// character store's lesson: one file on NTFS was two on ext4).
pub(crate) fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    let clean = |words: &str| -> String {
        words
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    match instance {
        Some(instance) => dir.join(format!("{}_{}.json", clean(instance), clean(character))),
        None => dir.join(format!("{}.json", clean(character))),
    }
}

#[cfg(test)]
mod named_tests {
    use super::*;

    /// A layout saved by name reads back whole for anyone, is listed, and
    /// a name no file can have is refused.
    #[test]
    fn a_layout_is_kept_by_name_for_any_character() {
        let dir = std::env::temp_dir().join(format!("hydra-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut layout = Layout::fitted(egui::Vec2::new(900.0, 600.0));
        layout.grid = 12.0;
        let path = layout.save_named(&dir, "hunting").expect("saved");
        assert!(path.ends_with("named/hunting.json") || path.ends_with("named\\hunting.json"));
        assert_eq!(Layout::load_named(&dir, "hunting"), Some(layout));
        assert_eq!(Layout::load_named(&dir, "resting"), None);
        assert_eq!(named_layouts(&dir), ["hunting"]);
        assert!(
            Layout::fitted(egui::Vec2::new(900.0, 600.0))
                .save_named(&dir, "../escape")
                .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
