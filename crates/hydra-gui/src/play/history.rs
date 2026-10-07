//! What was sent from a play window, kept per character so a restart does
//! not lose it: one line a command, oldest first, in the layouts folder
//! beside the character's layout, `<game>_<name>.txt`.
//!
//! This is its file; the walking is `hydra_ui::History`'s. A file that
//! cannot be read starts the history empty, and the next line sent writes
//! it anew. It is written off the window's thread
//! ([`crate::store::Later`]), so sending a line never waits on the disk.

use std::path::{Path, PathBuf};

use hydra_ui::History;

use super::Play;

/// The history file of `character` on `instance`, in `dir`.
pub(super) fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    crate::layout::character_file(dir, instance, character).with_extension("txt")
}

/// `character`'s history on `instance`, read from `dir`; none there, or
/// one that cannot be read, is empty.
pub(super) fn load(dir: &Path, instance: Option<&str>, character: &str) -> History {
    let text = std::fs::read_to_string(file(dir, instance, character)).unwrap_or_default();
    History::of(text.lines().map(str::to_owned))
}

impl Play {
    /// Keep only lines of `min` characters or more in the history, from now.
    pub(crate) fn history_min(&mut self, min: usize) {
        self.history.set_min_length(min);
    }

    /// What is typed, sent: taken from the input, kept in the history
    /// unless it is the newest line again, and the history written to its
    /// file. Nothing for an empty line.
    pub(super) fn enter(&mut self) -> Option<String> {
        let kept = self.history.lines().len();
        let newest = self.history.lines().last().cloned();
        let line = self.history.enter(&mut self.input)?;
        let changed =
            self.history.lines().len() != kept || self.history.lines().last() != newest.as_ref();
        if changed && let Some(dir) = &self.layouts {
            let mut text = self.history.lines().join("\n");
            text.push('\n');
            let path = file(dir, self.instance.as_deref(), &self.name);
            self.history_saves.write(dir, path, text.into_bytes());
        }
        Some(line)
    }
}
