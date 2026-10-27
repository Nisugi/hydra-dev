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

pub use hydra_session::store::save_bytes;
#[cfg(test)]
pub use hydra_session::store::save_json;

/// How long a batch gathers changes before they are written: a minute,
/// so a disk is written to at most once a minute while Hydra is played.
/// What a crash or a pulled plug takes is at most that minute's changes;
/// Hydra closing writes them first.
pub const BATCH: Duration = Duration::from_mins(1);

/// Whether a file's text reads as what is about to be written over it.
pub type Reads = fn(&str) -> bool;

/// An edit to a file's text: what it becomes, or why it cannot.
pub type Edit = Box<dyn FnOnce(&str) -> Result<String, String> + Send>;

/// An edit to a file's bytes: a picture's.
type Bytes = Box<dyn FnOnce(Vec<u8>) -> Result<Vec<u8>, String> + Send>;

/// One change to a file.
enum Change {
    /// The whole file; the one there first kept aside when it does not
    /// `reads` (`crate::layout::keep_unread`).
    Whole {
        bytes: Vec<u8>,
        reads: Option<Reads>,
    },
    /// An edit to the file as it stands.
    Edit(Bytes),
    /// The file a copy of another.
    Copy(PathBuf),
}

/// The changes waiting for one file, and its folder.
struct Waiting {
    dir: PathBuf,
    changes: Vec<Change>,
    /// Made holding the file as the binary's commands change it
    /// (`hydra_session::store::changing`): the highlights.
    locked: bool,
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
    /// Each failure not yet told, for the hub to say.
    untold: Vec<String>,
}

/// The batches, and the thread that writes them.
pub struct Saves {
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
pub fn saves() -> &'static Arc<Saves> {
    static SAVES: OnceLock<Arc<Saves>> = OnceLock::new();
    SAVES.get_or_init(|| Saves::start(BATCH, cfg!(any(test, feature = "inline"))))
}

/// `bytes` written to `path` in `dir`, with the batch.
pub fn whole(dir: &Path, path: &Path, bytes: Vec<u8>) {
    saves().change(dir, path, Change::Whole { bytes, reads: None });
}

/// [`whole`], the file there first kept aside when it does not `reads`.
pub fn whole_keeping_unread(dir: &Path, path: &Path, bytes: Vec<u8>, reads: Reads) {
    let reads = Some(reads);
    saves().change(dir, path, Change::Whole { bytes, reads });
}

/// `edit` made to the file at `path` in `dir`, with the batch.
pub fn edit(dir: &Path, path: &Path, edit: Edit) {
    saves().change(dir, path, text(edit));
}

/// [`edit`], made holding the file as the binary's commands that change it
/// do (`hydra_session::store::changing`), so neither's change is lost.
pub fn edit_locked(dir: &Path, path: &Path, edit: Edit) {
    saves().changed(dir, path, text(edit), true);
}

/// `edit` made to the bytes of the file at `path` in `dir`, with the batch:
/// a picture's.
pub fn edit_bytes(
    dir: &Path,
    path: &Path,
    edit: impl FnOnce(Vec<u8>) -> Result<Vec<u8>, String> + Send + 'static,
) {
    saves().change(dir, path, Change::Edit(Box::new(edit)));
}

/// A text edit as an edit of bytes.
fn text(edit: Edit) -> Change {
    Change::Edit(Box::new(move |bytes: Vec<u8>| {
        edit(&String::from_utf8_lossy(&bytes)).map(String::into_bytes)
    }))
}

/// The file at `from` copied to `path` in `dir`, with the batch.
pub fn copy(dir: &Path, path: &Path, from: PathBuf) {
    saves().change(dir, path, Change::Copy(from));
}

/// Whether a change to `path` waits to be written, or is being.
#[must_use]
pub fn pending(path: &Path) -> bool {
    let state = lock(&saves().state);
    state.waiting.contains_key(path) || state.writing.contains(path)
}

/// Whether a change to any of `character`'s files waits to be written, or
/// is being: those named from its layout file (`kept::file`), `.json`,
/// `.history.txt`, `.hotbars.toml` and the rest.
#[must_use]
pub fn pending_for(character: &Path) -> bool {
    let Some(stem) = character.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    let dir = character.parent();
    let of_character = |path: &Path| {
        path.parent() == dir
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.strip_prefix(stem)
                        .is_some_and(|rest| rest.starts_with('.'))
                })
    };
    let state = lock(&saves().state);
    state.waiting.keys().any(|path| of_character(path))
        || state.writing.iter().any(|path| of_character(path))
}

/// Why the last write of `path` failed, while it has.
#[must_use]
pub fn failed(path: &Path) -> Option<String> {
    lock(&saves().state).failed.get(path).cloned()
}

/// Each write that failed since last asked, said: whatever asked for it
/// may have moved on, so the hub says it.
#[must_use]
pub fn untold() -> Vec<String> {
    std::mem::take(&mut lock(&saves().state).untold)
}

/// Everything waiting written now, waited for: Hydra closing.
pub fn flush() {
    saves().flush();
}

impl Saves {
    /// Batches gathering for `batch`, written on a thread of their own, or
    /// each change at once when `inline`.
    #[must_use]
    pub fn start(batch: Duration, inline: bool) -> Arc<Self> {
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
                .spawn(move || hydra_mem::part(hydra_mem::Part::WindowThreads, || writer.run()));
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
        self.changed(dir, path, change, false);
    }

    fn changed(&self, dir: &Path, path: &Path, change: Change, locked: bool) {
        if self.inline {
            let result = held(path, locked, || write(path, dir, vec![change]));
            self.record(path, result);
            return;
        }
        let mut state = lock(&self.state);
        state.since.get_or_insert_with(Instant::now);
        let waiting = state
            .waiting
            .entry(path.to_owned())
            .or_insert_with(|| Waiting {
                dir: dir.to_owned(),
                changes: Vec::new(),
                locked: false,
            });
        waiting.locked |= locked;
        waiting.changes.push(change);
        self.wake.notify_all();
    }

    fn record(&self, path: &Path, result: Result<(), String>) {
        let mut state = lock(&self.state);
        match result {
            Ok(()) => {
                state.failed.remove(path);
            }
            Err(why) => {
                state
                    .untold
                    .push(format!("{} was not saved: {why}", path.display()));
                state.failed.insert(path.to_owned(), why);
            }
        }
    }

    /// Everything waiting written now, waited for.
    pub fn flush(&self) {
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
            // A change made while a batch is written is waited for too: the
            // batch the flush asked for taken, it asks again for this one,
            // or the change would wait out the next batch's whole time.
            if !state.waiting.is_empty() && !state.flush {
                state.flush = true;
                self.wake.notify_all();
            }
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
                let (dir, changes) = (waiting.dir, waiting.changes);
                let result = held(&path, waiting.locked, || write(&path, &dir, changes));
                self.record(&path, result);
            }
            lock(&self.state).writing.clear();
            self.wake.notify_all();
        }
    }
}

/// `write` made, holding `path` as the binary's commands do when `locked`.
fn held<T>(path: &Path, locked: bool, write: impl FnOnce() -> T) -> T {
    if locked {
        hydra_session::store::changing(path, write)
    } else {
        write()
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
                    crate::kept::keep_unread(path, reads).map_err(|why| why.to_string())?;
                }
                text = Some(bytes);
            }
            Change::Edit(edit) => {
                let now = match text.take() {
                    Some(bytes) => bytes,
                    None => read_bytes(path)?,
                };
                text = Some(edit(now)?);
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
fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(why) => Err(format!("{}: {why}", path.display())),
    }
}

/// One owner's writes: the file it last wrote, to say why that failed.
#[derive(Debug, Default)]
pub struct Later {
    last: Option<PathBuf>,
}

impl Later {
    /// `bytes` written to `path` in `dir`, with the batch.
    pub fn write(&mut self, dir: &Path, path: PathBuf, bytes: Vec<u8>) {
        whole(dir, &path, bytes);
        self.last = Some(path);
    }

    /// [`Self::write`], the file there first kept aside when it does not
    /// `reads`: a layout.
    pub fn write_keeping_unread(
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
    pub fn failed(&self) -> Option<String> {
        self.last.as_deref().and_then(failed)
    }

    /// Everything waiting written, and why the last write failed, if it did:
    /// for a frontend's tests.
    #[doc(hidden)]
    pub fn finish(&mut self) -> Option<String> {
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
        let began = lock(&saves.state).since;
        assert!(began.is_some(), "the first change starts the batch");
        std::thread::sleep(Duration::from_millis(100));
        saves.change(
            &dir,
            &path,
            text(Box::new(|text| Ok(format!("{text} two")))),
        );
        saves.change(
            &dir,
            &path,
            text(Box::new(|text| Ok(format!("{text} three")))),
        );
        assert_eq!(read(&path), None, "nothing before the batch ends");
        {
            let state = lock(&saves.state);
            assert!(state.waiting.contains_key(&path));
            // Not pushed back: the batch began when the first change was
            // made, whatever came after. Read from the state rather than
            // the clock, which a loaded machine makes no test of.
            assert_eq!(state.since, began, "a later change moved the batch");
        }
        while read(&path).is_none() {
            std::thread::sleep(Duration::from_millis(10));
        }
        let ended = start.elapsed();
        assert!(ended >= Duration::from_millis(300), "{ended:?}");
        assert_eq!(read(&path).as_deref(), Some("one two three"));
        // The next change: a batch of its own.
        saves.change(&dir, &path, whole("four"));
        saves.flush();
        assert_eq!(read(&path).as_deref(), Some("four"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A flush asked while a batch is being written also has written what
    /// comes meanwhile: it does not wait out the next batch's whole time.
    #[test]
    fn a_flush_writes_what_comes_while_it_waits() {
        let dir = folder("flush-meanwhile");
        let (first, second) = (dir.join("first.txt"), dir.join("second.txt"));
        let saves = Saves::start(Duration::from_mins(1), false);
        // The first file's write held until it is let go.
        let (go, held) = std::sync::mpsc::channel::<()>();
        saves.change(
            &dir,
            &first,
            text(Box::new(move |text| {
                let _ = held.recv();
                Ok(format!("{text}one"))
            })),
        );
        let (done, flushed) = std::sync::mpsc::channel();
        let flushing = Arc::clone(&saves);
        std::thread::spawn(move || {
            flushing.flush();
            let _ = done.send(());
        });
        while !lock(&saves.state).writing.contains(&first) {
            std::thread::sleep(Duration::from_millis(5));
        }
        // While the first is written, a change to the second.
        saves.change(
            &dir,
            &second,
            Change::Whole {
                bytes: b"two".to_vec(),
                reads: None,
            },
        );
        go.send(()).expect("let go");
        assert!(
            flushed.recv_timeout(Duration::from_secs(10)).is_ok(),
            "the flush waited out the batch"
        );
        assert_eq!(read(&first).as_deref(), Some("one"));
        assert_eq!(read(&second).as_deref(), Some("two"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An edit that cannot be made leaves the file as it was, and says why.
    #[test]
    fn an_edit_that_fails_is_said_and_the_file_kept() {
        let dir = folder("failed");
        let path = dir.join("bar.txt");
        std::fs::write(&path, "kept").unwrap();
        let saves = Saves::start(Duration::from_millis(50), false);
        saves.change(&dir, &path, text(Box::new(|_| Err("no".to_owned()))));
        saves.flush();
        assert_eq!(read(&path).as_deref(), Some("kept"));
        assert_eq!(
            lock(&saves.state).failed.get(&path).map(String::as_str),
            Some("no")
        );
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
            text(Box::new(|text| Ok(format!("{text}!")))),
        );
        saves.flush();
        assert_eq!(read(&path).as_deref(), Some("copied!"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
