//! Writing the files the windows keep -- a layout, the windows' places, the
//! hotbars, what was typed -- in batches, off the window's thread, so a
//! frame never waits on the disk and a file is never left half written:
//! the session's own write ([`hydra_session::store`]).
//!
//! **A batch is a fixed time.** The first change starts it; every change
//! made until it ends is written when it ends, together; it is never
//! pushed back. A change after that starts the next. Of several changes to
//! one file in a batch, each is made in order and the file written once:
//! a whole file asked for replaces what came before it, and an edit is made
//! to the file as it then stands.
//!
//! A window shows its change at once; the file follows. While a change to a
//! file waits, the window does not take a read of that file over its own
//! ([`pending`]). Hydra closing writes what waits first ([`flush`]).
//!
//! Under test, each change is written at once, so a test reads what it
//! wrote.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

pub(crate) use hydra_session::store::{save_bytes, save_json};

/// How long a batch gathers changes before they are written.
pub(crate) const BATCH: Duration = Duration::from_secs(2);

/// Whether a file's text reads as what is about to be written over it.
pub(crate) type Reads = fn(&str) -> bool;

/// An edit to a file's text: what it becomes, or why it cannot.
pub(crate) type Edit = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

/// One change to a file.
enum Change {
    /// The whole file; the one there first kept aside when it does not
    /// `reads` (`crate::layout::keep_unread`).
    Whole { bytes: Vec<u8>, reads: Option<Reads> },
    /// An edit to the file as it stands.
    Edit(Edit),
    /// The file a copy of another.
    Copy(PathBuf),
}

/// The changes waiting for one file, and its folder.
struct Waiting {
    dir: PathBuf,
    changes: Vec<Change>,
}

#[derive(Default)]
struct State {
    waiting: BTreeMap<PathBuf, Waiting>,
    /// When the batch under way began; none while none is.
    since: Option<Instant>,
    /// The files being written now.
    writing: BTreeSet<PathBuf>,
    /// A flush asked for: the batch written now.
    flush: bool,
    /// Why each file's last write failed, while it has.
    failed: HashMap<PathBuf, String>,
}

/// The batches, and the thread that writes them.
pub(crate) struct Saves {
    state: Mutex<State>,
    wake: Condvar,
    /// How long a batch gathers.
    batch: Duration,
    /// Each change written where it is asked.
    inline: bool,
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hydra's batches, their thread started the first time one is asked for.
pub(crate) fn saves() -> &'static Arc<Saves> {
    static SAVES: OnceLock<Arc<Saves>> = OnceLock::new();
    SAVES.get_or_init(|| Saves::start(BATCH, cfg!(test)))
}

/// `bytes` written to `path` in `dir`, with the batch.
pub(crate) fn whole(dir: &Path, path: &Path, bytes: Vec<u8>) {
    saves().change(dir, path, Change::Whole { bytes, reads: None });
}

/// [`whole`], the file there first kept aside when it does not `reads`.
pub(crate) fn whole_keeping_unread(dir: &Path, path: &Path, bytes: Vec<u8>, reads: Reads) {
    let reads = Some(reads);
    saves().change(dir, path, Change::Whole { bytes, reads });
}

/// `edit` made to the file at `path` in `dir`, with the batch.
pub(crate) fn edit(dir: &Path, path: &Path, edit: Edit) {
    saves().change(dir, path, Change::Edit(edit));
}

/// The file at `from` copied to `path` in `dir`, with the batch.
pub(crate) fn copy(dir: &Path, path: &Path, from: PathBuf) {
    saves().change(dir, path, Change::Copy(from));
}

/// Whether a change to `path` waits to be written, or is being.
pub(crate) fn pending(path: &Path) -> bool {
    let state = lock(&saves().state);
    state.waiting.contains_key(path) || state.writing.contains(path)
}

/// Why the last write of `path` failed, while it has.
pub(crate) fn failed(path: &Path) -> Option<String> {
    lock(&saves().state).failed.get(path).cloned()
}

/// Everything waiting written now, waited for: Hydra closing.
pub(crate) fn flush() {
    saves().flush();
}

impl Saves {
    /// Batches gathering for `batch`, written on a thread of their own, or
    /// each change at once when `inline`.
    pub(crate) fn start(batch: Duration, inline: bool) -> Arc<Self> {
        let saves = Arc::new(Self {
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
            batch,
            inline,
        });
        if !inline {
            let writer = Arc::clone(&saves);
            let started = std::thread::Builder::new()
                .name("hydra-saves".to_owned())
                .spawn(move || writer.run());
            if started.is_err() {
                return Arc::new(Self {
                    state: Mutex::new(State::default()),
                    wake: Condvar::new(),
                    batch,
                    inline: true,
                });
            }
        }
        saves
    }

    fn change(&self, dir: &Path, path: &Path, change: Change) {
        if self.inline {
            let result = write(path, dir, vec![change]);
            self.record(path, result);
            return;
        }
        let mut state = lock(&self.state);
        state.since.get_or_insert_with(Instant::now);
        state
            .waiting
            .entry(path.to_owned())
            .or_insert_with(|| Waiting {
                dir: dir.to_owned(),
                changes: Vec::new(),
            })
            .changes
            .push(change);
        self.wake.notify_all();
    }

    fn record(&self, path: &Path, result: Result<(), String>) {
        let mut state = lock(&self.state);
        match result {
            Ok(()) => state.failed.remove(path),
            Err(why) => state.failed.insert(path.to_owned(), why),
        };
    }

    /// Everything waiting written now, waited for.
    pub(crate) fn flush(&self) {
        if self.inline {
            return;
        }
        let mut state = lock(&self.state);
        if state.waiting.is_empty() && state.writing.is_empty() {
            return;
        }
        state.flush = true;
        self.wake.notify_all();
        while !state.waiting.is_empty() || !state.writing.is_empty() {
            state = self
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The thread: each batch, written once its time is up or a flush asks.
    fn run(&self) {
        loop {
            let batch = {
                let mut state = lock(&self.state);
                loop {
                    match state.since {
                        None => {
                            state = self
                                .wake
                                .wait(state)
                                .unwrap_or_else(PoisonError::into_inner);
                        }
                        Some(since) => {
                            let left = self.batch.saturating_sub(since.elapsed());
                            if state.flush || left.is_zero() {
                                break;
                            }
                            state = self
                                .wake
                                .wait_timeout(state, left)
                                .unwrap_or_else(PoisonError::into_inner)
                                .0;
                        }
                    }
                }
                state.since = None;
                state.flush = false;
                let batch = std::mem::take(&mut state.waiting);
                state.writing = batch.keys().cloned().collect();
                batch
            };
            for (path, waiting) in batch {
                let result = write(&path, &waiting.dir, waiting.changes);
                self.record(&path, result);
            }
            lock(&self.state).writing.clear();
            self.wake.notify_all();
        }
    }
}

/// The changes to the file at `path` in `dir` made, in order, and it
/// written once.
fn write(path: &Path, dir: &Path, changes: Vec<Change>) -> Result<(), String> {
    // What the file is to become; none while it stands as it is.
    let mut text: Option<Vec<u8>> = None;
    for change in changes {
        match change {
            Change::Whole { bytes, reads } => {
                if let Some(reads) = reads
                    && text.is_none()
                {
                    crate::layout::keep_unread(path, reads).map_err(|why| why.to_string())?;
                }
                text = Some(bytes);
            }
            Change::Edit(edit) => {
                let now = match text.take() {
                    Some(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                    None => read_or_empty(path)?,
                };
                text = Some(edit(&now)?.into_bytes());
            }
            Change::Copy(from) => {
                std::fs::create_dir_all(dir).map_err(|why| why.to_string())?;
                std::fs::copy(&from, path).map_err(|why| format!("{}: {why}", from.display()))?;
                text = None;
            }
        }
    }
    match text {
        Some(bytes) => save_bytes(dir, path, &bytes).map_err(|why| why.to_string()),
        None => Ok(()),
    }
}

/// The file at `path`, or nothing when there is none yet.
fn read_or_empty(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(why) => Err(format!("{}: {why}", path.display())),
    }
}

/// One owner's writes: the file it last wrote, to say why that failed.
#[derive(Debug, Default)]
pub(crate) struct Later {
    last: Option<PathBuf>,
}

impl Later {
    /// `bytes` written to `path` in `dir`, with the batch.
    pub(crate) fn write(&mut self, dir: &Path, path: PathBuf, bytes: Vec<u8>) {
        whole(dir, &path, bytes);
        self.last = Some(path);
    }

    /// [`Self::write`], the file there first kept aside when it does not
    /// `reads`: a layout.
    pub(crate) fn write_keeping_unread(
        &mut self,
        dir: &Path,
        path: PathBuf,
        bytes: Vec<u8>,
        reads: Reads,
    ) {
        whole_keeping_unread(dir, &path, bytes, reads);
        self.last = Some(path);
    }

    /// Why the last write failed, while it has.
    pub(crate) fn failed(&self) -> Option<String> {
        self.last.as_deref().and_then(failed)
    }

    /// Everything waiting written, and why the last write failed, if it did.
    #[cfg(test)]
    pub(crate) fn finish(&mut self) -> Option<String> {
        flush();
        self.failed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-saves-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn read(path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    /// The first change starts a batch, and what comes before it ends is
    /// written with it, in order; nothing is written before. A change after
    /// it starts the next batch, which is not the first pushed back.
    #[test]
    fn a_batch_is_a_fixed_time_and_its_changes_are_written_together() {
        let dir = folder("batch");
        let path = dir.join("bar.txt");
        let saves = Saves::start(Duration::from_millis(300), false);
        let start = Instant::now();
        let whole = |text: &str| Change::Whole {
            bytes: text.as_bytes().to_vec(),
            reads: None,
        };
        saves.change(&dir, &path, whole("one"));
        std::thread::sleep(Duration::from_millis(100));
        saves.change(
            &dir,
            &path,
            Change::Edit(Box::new(|text| Ok(format!("{text} two")))),
        );
        saves.change(
            &dir,
            &path,
            Change::Edit(Box::new(|text| Ok(format!("{text} three")))),
        );
        assert_eq!(read(&path), None, "nothing before the batch ends");
        assert!(lock(&saves.state).waiting.contains_key(&path));
        while read(&path).is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }
        let ended = start.elapsed();
        assert!(ended >= Duration::from_millis(300), "{ended:?}");
        assert!(ended < Duration::from_millis(390), "not pushed back: {ended:?}");
        assert_eq!(read(&path).as_deref(), Some("one two three"));
        // The next change: a batch of its own.
        saves.change(&dir, &path, whole("four"));
        saves.flush();
        assert_eq!(read(&path).as_deref(), Some("four"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An edit that cannot be made leaves the file as it was, and says why.
    #[test]
    fn an_edit_that_fails_is_said_and_the_file_kept() {
        let dir = folder("failed");
        let path = dir.join("bar.txt");
        std::fs::write(&path, "kept").unwrap();
        let saves = Saves::start(Duration::from_millis(50), false);
        saves.change(&dir, &path, Change::Edit(Box::new(|_| Err("no".to_owned()))));
        saves.flush();
        assert_eq!(read(&path).as_deref(), Some("kept"));
        assert_eq!(lock(&saves.state).failed.get(&path).map(String::as_str), Some("no"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A copy, then an edit to it: both made, in order.
    #[test]
    fn a_copy_then_an_edit_are_made_in_order() {
        let dir = folder("copy");
        let (from, path) = (dir.join("from.txt"), dir.join("icons").join("to.txt"));
        std::fs::write(&from, "copied").unwrap();
        let saves = Saves::start(Duration::from_millis(50), false);
        saves.change(&dir.join("icons"), &path, Change::Copy(from));
        saves.change(
            &dir.join("icons"),
            &path,
            Change::Edit(Box::new(|text| Ok(format!("{text}!")))),
        );
        saves.flush();
        assert_eq!(read(&path).as_deref(), Some("copied!"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
