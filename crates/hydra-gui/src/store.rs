//! Writing a file the windows keep -- a layout, the tracked effects, a
//! doll's calibrated picture -- so it is never left half written: the
//! session's own write ([`hydra_session::store`]), which keeps a
//! character's facts the same way.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;

pub(crate) use hydra_session::store::{save_bytes, save_json};

/// Whether a file's text reads as what is about to be written over it.
pub(crate) type Reads = fn(&str) -> bool;

/// One write: the folder, the file and what goes in it; and, for a file
/// kept aside when it does not read, what reading is.
type Job = (PathBuf, PathBuf, Vec<u8>, Option<Reads>);

/// Files written off the window's thread, so a write's sync never holds up
/// a frame. Writes wait in order on one thread of their own; of several
/// waiting for one file, only the newest is made. [`Later::finish`], and
/// dropping it, wait for every write asked for. Under test, each is made
/// at once, so a test reads what it wrote, unless [`Later::threaded`].
#[derive(Debug, Default)]
pub(crate) struct Later {
    tell: Option<mpsc::Sender<Job>>,
    thread: Option<JoinHandle<()>>,
    failed: Arc<Mutex<Option<String>>>,
    /// Written on its thread under test too.
    threaded: bool,
}

impl Later {
    /// One that writes on a thread of its own, under test too.
    #[cfg(test)]
    pub(crate) fn threaded() -> Self {
        Self {
            tell: None,
            thread: None,
            failed: Arc::default(),
            threaded: true,
        }
    }

    /// Write `bytes` to `path` in `dir`, atomically, soon.
    pub(crate) fn write(&mut self, dir: PathBuf, path: PathBuf, bytes: Vec<u8>) {
        self.send((dir, path, bytes, None));
    }

    /// [`Self::write`], the file there first kept aside when it does not
    /// read (`crate::layout::keep_unread`): a layout.
    pub(crate) fn write_keeping_unread(
        &mut self,
        dir: PathBuf,
        path: PathBuf,
        bytes: Vec<u8>,
        reads: Reads,
    ) {
        self.send((dir, path, bytes, Some(reads)));
    }

    fn send(&mut self, job: Job) {
        if cfg!(test) && !self.threaded {
            *lock(&self.failed) = made(job);
            return;
        }
        if self.tell.is_none() {
            let (tell, told) = mpsc::channel::<Job>();
            let failed = Arc::clone(&self.failed);
            self.thread = std::thread::Builder::new()
                .name("hydra-later".to_owned())
                .spawn(move || writes(&told, &failed))
                .ok();
            self.tell = Some(tell);
        }
        let unsent = match &self.tell {
            Some(tell) => tell.send(job).err().map(|unsent| unsent.0),
            None => Some(job),
        };
        // No thread to write it: written here instead.
        if let Some(job) = unsent {
            *lock(&self.failed) = made(job);
        }
    }

    /// Why the last write failed, if it did.
    pub(crate) fn failed(&self) -> Option<String> {
        lock(&self.failed).clone()
    }

    /// Wait for every write asked for, and say why the last failed, if it
    /// did.
    pub(crate) fn finish(&mut self) -> Option<String> {
        self.tell = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.failed()
    }
}

impl Drop for Later {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One write made: why it failed, if it did.
fn made((dir, path, bytes, reads): Job) -> Option<String> {
    if let Some(reads) = reads
        && let Err(why) = crate::layout::keep_unread(&path, reads)
    {
        return Some(why.to_string());
    }
    save_bytes(&dir, &path, &bytes)
        .err()
        .map(|why| why.to_string())
}

/// The writer's thread: each write as it comes, the newest of any waiting
/// for one file.
fn writes(told: &mpsc::Receiver<Job>, failed: &Mutex<Option<String>>) {
    while let Ok(first) = told.recv() {
        let mut waiting = BTreeMap::new();
        for job in std::iter::once(first).chain(told.try_iter()) {
            waiting.insert(job.1.clone(), job);
        }
        for job in waiting.into_values() {
            *lock(failed) = made(job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Later;

    /// Writes made later are on disk once finished, the newest of a file's
    /// last; a failure is said.
    #[test]
    fn later_writes_are_made_and_the_newest_wins() {
        let dir = std::env::temp_dir().join(format!("hydra-later-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("history.txt");
        let mut later = Later::threaded();
        for n in 0..50 {
            later.write(dir.clone(), path.clone(), format!("{n}\n").into_bytes());
        }
        assert_eq!(later.finish(), None);
        assert_eq!(std::fs::read_to_string(&path).ok().as_deref(), Some("49\n"));

        // A folder where the file should be: the write fails, and says so.
        let mut failing = Later::threaded();
        failing.write(dir.clone(), dir.clone(), b"x".to_vec());
        assert!(failing.finish().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
