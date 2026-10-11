//! What was sent from a character's command line, kept per character so a
//! restart does not lose it: one line a command, oldest first, in the
//! layouts folder beside the character's layout, `<game>_<name>.txt`.
//!
//! This is its file; the walking is `hydra_ui::History`'s. A file that
//! cannot be read starts the history empty, and the next line sent writes
//! it anew. It is written off the caller's thread ([`Later`]), so sending a
//! line never waits on the disk.

use std::path::{Path, PathBuf};

use hydra_ui::History;

use crate::store::Later;

/// The history file of `character` on `instance`, in `dir`.
#[must_use]
pub fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    crate::kept::file(dir, instance, character).with_extension("txt")
}

/// `character`'s history on `instance`, read from `dir`; none there, or
/// one that cannot be read, is empty.
#[must_use]
pub fn load(dir: &Path, instance: Option<&str>, character: &str) -> History {
    let text = std::fs::read_to_string(file(dir, instance, character)).unwrap_or_default();
    History::of(text.lines().map(str::to_owned))
}

/// `history` written to `character`'s file on `instance` in `dir` by
/// `later`, with the next batch of saves.
pub fn save(
    later: &mut Later,
    dir: &Path,
    (instance, character): (Option<&str>, &str),
    history: &History,
) {
    let mut text = history.lines().join("\n");
    text.push('\n');
    later.write(dir, file(dir, instance, character), text.into_bytes());
}
