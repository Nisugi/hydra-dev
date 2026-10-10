//! The highlights every character's story looks through, shared between the
//! window, which reads the file when it changes, and each character's feed,
//! which builds its own from them; and the desk that plays their sounds and
//! shows their notifications.
//!
//! The feed runs whether the character's window is open or not, so a
//! character nobody is watching still sounds.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use hydra_ui::highlight::{HighlightFile, Matcher};
use hydra_ui::story::Call;

/// One call for attention, and whose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    /// The character whose highlight called.
    pub character: String,
    /// What it called for.
    pub call: Call,
    /// The window's volume, a percent, when the call was made.
    pub master: u8,
}

/// What plays a highlight's sounds and shows its notifications, given each
/// call: the window's, which has the speakers and the desktop.
pub type Desk = Arc<dyn Fn(Called) + Send + Sync>;

/// The highlights, shared: clones are the same.
#[derive(Clone, Default)]
pub struct Highlights(Arc<Shared>);

struct Shared {
    /// How many times the highlights have been set; 0, never.
    generation: AtomicU64,
    file: Mutex<Arc<HighlightFile>>,
    desk: OnceLock<Desk>,
    /// The window's volume, a percent, which every sound is scaled by.
    volume: AtomicU8,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            generation: AtomicU64::default(),
            file: Mutex::default(),
            desk: OnceLock::new(),
            volume: AtomicU8::new(100),
        }
    }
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
    pub fn set(&self, file: HighlightFile) {
        *self.0.file.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(file);
        self.0.generation.fetch_add(1, Ordering::Release);
    }

    /// `change` made at once to the highlights every story looks through,
    /// and to the file in the data folder `dir` with the next batch of saves
    /// (`crate::store`), holding it as `.highlight` does. What it said.
    ///
    /// # Errors
    ///
    /// Why `change` refused; nothing is changed.
    pub fn change<F>(&self, dir: &Path, change: F) -> Result<String, String>
    where
        F: Fn(&mut HighlightFile) -> Result<String, String> + Send + 'static,
    {
        let mut file = (*self.file()).clone();
        let said = change(&mut file)?;
        self.set(file);
        let path = dir.join(hydra_ui::highlight::FILE);
        crate::store::edit_locked(
            dir,
            &path,
            Box::new(move |text: &str| {
                let mut file = HighlightFile::parse(text)?;
                change(&mut file)?;
                Ok(file.to_toml())
            }),
        );
        Ok(said)
    }

    /// How many times they have been set.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.0.generation.load(Ordering::Acquire)
    }

    /// The highlights `character` (`GAME:Name`) has now, built, and the
    /// generation they are.
    pub fn for_character(&self, character: &str) -> (u64, Arc<Matcher>) {
        let generation = self.generation();
        let file = Arc::clone(&self.0.file.lock().unwrap_or_else(PoisonError::into_inner));
        (generation, Arc::new(Matcher::new(&file, character).0))
    }

    /// The highlights file as last set.
    #[must_use]
    pub fn file(&self) -> Arc<HighlightFile> {
        Arc::clone(&self.0.file.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The desk `start` makes, the first time: a second is not made.
    pub fn start_desk(&self, start: impl FnOnce() -> Desk) {
        if self.0.desk.get().is_none() {
            let _ = self.0.desk.set(start());
        }
    }

    /// Every sound from now at `volume` percent of its own loudness: the
    /// Window page's.
    pub fn set_volume(&self, volume: u8) {
        self.0.volume.store(volume.min(100), Ordering::Relaxed);
    }

    /// `character`'s highlight called for `call`.
    pub fn call(&self, character: &str, call: Call) {
        if let Some(desk) = self.0.desk.get() {
            desk(Called {
                character: character.to_owned(),
                call,
                master: self.0.volume.load(Ordering::Relaxed),
            });
        }
    }
}

/// The highlights file as the window last read it: off its thread
/// (`crate::disk`), once a second at most.
#[derive(Debug, Default)]
pub struct Watched {
    /// The read last set, by its generation; `None`, none yet, or one is
    /// wanted at once.
    seen: Option<u64>,
}

impl Watched {
    /// Read the highlights file in `dir` into `highlights` when it has come,
    /// gone or changed, once a second at most; `repaint` drawn again when a
    /// read is made. What to tell the player: why it did not read, or which
    /// highlights cannot be used.
    pub fn read_again(
        &mut self,
        dir: &Path,
        highlights: &Highlights,
        repaint: Option<&crate::disk::Repaint>,
    ) -> Option<String> {
        let path: PathBuf = dir.join(hydra_ui::highlight::FILE);
        let key = format!("highlights:{}", path.display());
        let disk = crate::disk::Disk::hydras();
        if self.seen.is_none() {
            disk.look_again(&key);
        }
        let owned = dir.to_owned();
        let (generation, read) = disk.kept(&key, &path, repaint, move |_| {
            Some(HighlightFile::load(&owned))
        })?;
        // A change of the editor's waits to be written: the file is not
        // taken over it.
        if self.seen == Some(generation) || crate::store::pending(&path) {
            return None;
        }
        self.seen = Some(generation);
        match read {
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
