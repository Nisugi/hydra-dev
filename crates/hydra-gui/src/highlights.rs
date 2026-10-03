//! The highlights every character's story looks through, shared between the
//! window, which reads the file when it changes, and each character's feed,
//! which builds its own from them; and the desk that plays their sounds and
//! shows their notifications.
//!
//! The feed runs whether the character's window is open or not, so a
//! character nobody is watching still sounds.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Instant, SystemTime};

use hydra_ui::highlight::{HighlightFile, Matcher};
use hydra_ui::story::Call;

use crate::attention::Called;

/// The highlights, shared: clones are the same.
#[derive(Clone, Default)]
pub struct Highlights(Arc<Shared>);

#[derive(Default)]
struct Shared {
    /// How many times the highlights have been set; 0, never.
    generation: AtomicU64,
    file: Mutex<Arc<HighlightFile>>,
    desk: OnceLock<Sender<Called>>,
}

impl std::fmt::Debug for Highlights {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Highlights")
            .field("generation", &self.generation())
            .finish_non_exhaustive()
    }
}

impl Highlights {
    /// Every character's feed builds its own from `file` at its next line.
    pub(crate) fn set(&self, file: HighlightFile) {
        *self.0.file.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(file);
        self.0.generation.fetch_add(1, Ordering::Release);
    }

    /// How many times they have been set.
    pub(crate) fn generation(&self) -> u64 {
        self.0.generation.load(Ordering::Acquire)
    }

    /// The highlights `character` (`GAME:Name`) has now, built, and the
    /// generation they are.
    pub(crate) fn for_character(&self, character: &str) -> (u64, Arc<Matcher>) {
        let generation = self.generation();
        let file = Arc::clone(&self.0.file.lock().unwrap_or_else(PoisonError::into_inner));
        (generation, Arc::new(Matcher::new(&file, character).0))
    }

    /// The highlights file as last set.
    pub(crate) fn file(&self) -> Arc<HighlightFile> {
        Arc::clone(&self.0.file.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Start the desk, the sounds under the data folder `dir`. Once.
    pub(crate) fn start_desk(&self, dir: &Path) {
        if self.0.desk.get().is_none() {
            let _ = self.0.desk.set(crate::attention::start(dir));
        }
    }

    /// `character`'s highlight called for `call`.
    pub(crate) fn call(&self, character: &str, call: Call) {
        if let Some(desk) = self.0.desk.get() {
            let _ = desk.send(Called {
                character: character.to_owned(),
                call,
            });
        }
    }
}

/// The highlights file as the window last read it.
#[derive(Debug, Default)]
pub(crate) struct Watched {
    /// When the file was last looked at.
    checked: Option<Instant>,
    /// Whether it has been read.
    read: bool,
    /// Its modified time when last read; `None`, no file.
    modified: Option<SystemTime>,
}

impl Watched {
    /// Read the highlights file in `dir` into `highlights` when it has come,
    /// gone or changed, once a second at most. What to tell the player: why
    /// it did not read, or which highlights cannot be used.
    pub(crate) fn read_again(&mut self, dir: &Path, highlights: &Highlights) -> Option<String> {
        let now = Instant::now();
        if self
            .checked
            .is_some_and(|checked| now.duration_since(checked).as_secs() < 1)
        {
            return None;
        }
        self.checked = Some(now);
        let path: PathBuf = dir.join(hydra_ui::highlight::FILE);
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if self.read && self.modified == modified {
            return None;
        }
        self.read = true;
        self.modified = modified;
        match HighlightFile::load(dir) {
            Ok(file) => {
                let problems = Matcher::check(&file);
                highlights.set(file);
                (!problems.is_empty()).then(|| {
                    let more = problems.len().saturating_sub(3);
                    format!(
                        "{} highlight(s) not used: {}{}",
                        problems.len(),
                        problems[..problems.len().min(3)].join("; "),
                        if more > 0 {
                            format!("; and {more} more")
                        } else {
                            String::new()
                        }
                    )
                })
            }
            Err(why) => Some(format!("The highlights were not read: {why}")),
        }
    }
}
