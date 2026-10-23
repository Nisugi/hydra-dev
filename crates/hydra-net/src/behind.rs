//! A file written behind its writer: what is written is handed to a thread
//! of the file's own and written there, so the task that writes -- a
//! session's, which holds the game's connection -- never waits on the disk.
//! A disk that stalls (a busy SSD, a build writing gigabytes to it) holds the
//! file's thread, never the game.
//!
//! What waits for the disk is held in memory, up to [`HELD_MOST`] a file;
//! past that, what more is written is left out and said once, rather than
//! the writer ever waiting. A flush hands over what is gathered and asks the
//! file's thread to flush; [`Behind::settle`] waits, a bounded time, until
//! all of it is written.
//!
//! Hydra waits for every file still being written before it exits
//! ([`settle_all`]): each file's thread, and any other writing thread that
//! holds a [`Live`], is counted until it ends.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

/// How much of one file may wait for the disk before what more is written
/// is left out.
pub const HELD_MOST: usize = 64 * 1024 * 1024;

/// How much is gathered before it is handed to the file's thread.
const GATHER: usize = 16 * 1024;

/// What the file's thread is asked to do.
enum Job {
    /// Write these bytes.
    Bytes(Vec<u8>),
    /// Flush what is written to the OS.
    Flush,
}

/// What a file and its thread share.
#[derive(Debug, Default)]
struct Shared {
    /// Bytes handed over and not yet written.
    held: AtomicUsize,
    /// Bytes left out, the disk having fallen too far behind.
    left_out: AtomicU64,
    /// The disk refused a write: said once.
    failed: AtomicBool,
    /// Jobs handed over and not yet done.
    pending: Mutex<usize>,
    /// Told each time a job is done.
    done: Condvar,
}

impl Shared {
    /// One job handed over.
    fn begun(&self) {
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    }

    /// One job done, or never handed over after all.
    fn ended(&self) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        *pending = pending.saturating_sub(1);
        self.done.notify_all();
    }
}

/// A file written by a thread of its own.
#[derive(Debug)]
pub struct Behind {
    jobs: Option<mpsc::Sender<Job>>,
    shared: Arc<Shared>,
    gathered: Vec<u8>,
    /// What the file is, for what is said about it.
    name: String,
    /// Bytes left out since the disk last took any: the gap under way.
    gap: u64,
    /// The gap's turn, not yet taken by [`Behind::gap`].
    turned: Option<Gap>,
}

/// A turn in what the file holds: what is written is being left out, or
/// is taken again after a gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    /// The disk fell too far behind: what more is written is left out.
    Began,
    /// The disk caught up: this many bytes were left out, and what is
    /// written is taken again.
    Ended(u64),
}

impl Behind {
    /// `file`, from now on written by a thread of its own; `name` says
    /// which file it is when anything about it is said.
    #[must_use]
    pub fn new(file: File, name: impl Into<String>) -> Self {
        let name = name.into();
        let shared = Arc::new(Shared::default());
        let (jobs, todo) = mpsc::channel::<Job>();
        let on_thread = Arc::clone(&shared);
        let said = name.clone();
        // Counted before the thread is made, not as it starts: an exit
        // between the two would otherwise find nothing still writing.
        let live = Live::new();
        let spawned = std::thread::Builder::new()
            .name("hydra-file".to_owned())
            .spawn(move || {
                let _live = live;
                let mut file = BufWriter::new(file);
                for job in todo {
                    let wrote = match job {
                        Job::Bytes(bytes) => {
                            let wrote = file.write_all(&bytes);
                            on_thread.held.fetch_sub(bytes.len(), Ordering::Relaxed);
                            wrote
                        }
                        Job::Flush => file.flush(),
                    };
                    if let Err(why) = wrote
                        && !on_thread.failed.swap(true, Ordering::Relaxed)
                    {
                        eprintln!("[hydra] {said}: not written: {why}");
                    }
                    on_thread.ended();
                }
                let _ = file.flush();
            });
        let jobs = match spawned {
            Ok(_) => Some(jobs),
            Err(why) => {
                eprintln!("[hydra] {name}: no thread to write it: {why}");
                None
            }
        };
        Self {
            jobs,
            shared,
            gathered: Vec::new(),
            name,
            gap: 0,
            turned: None,
        }
    }

    /// The turn the last write made, if one: a gap begun, or ended with
    /// what it lost. Taken: the file's writer notes it where it can, since
    /// the file itself holds no mark of what it is short of.
    pub fn gap(&mut self) -> Option<Gap> {
        self.turned.take()
    }

    /// Hand `job` to the file's thread.
    fn hand(&self, job: Job) {
        let Some(jobs) = &self.jobs else {
            return;
        };
        self.shared.begun();
        if jobs.send(job).is_err() {
            self.shared.ended();
        }
    }

    /// Hand over what is gathered: left out, and said once, when the disk is
    /// already [`HELD_MOST`] behind.
    fn hand_gathered(&mut self) {
        if self.gathered.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.gathered);
        let held = self.shared.held.load(Ordering::Relaxed);
        if held + bytes.len() > HELD_MOST {
            let before = self
                .shared
                .left_out
                .fetch_add(bytes.len() as u64, Ordering::Relaxed);
            if before == 0 {
                eprintln!(
                    "[hydra] {}: the disk is too far behind; what more comes is left out \
                     until it catches up",
                    self.name
                );
            }
            if self.gap == 0 {
                self.turned = Some(Gap::Began);
            }
            self.gap += bytes.len() as u64;
            return;
        }
        if self.gap > 0 {
            self.turned = Some(Gap::Ended(std::mem::take(&mut self.gap)));
        }
        self.shared.held.fetch_add(bytes.len(), Ordering::Relaxed);
        self.hand(Job::Bytes(bytes));
    }

    /// Wait, up to `most`, until everything written so far is on the file
    /// and flushed. Whether it all was in that time.
    pub fn settle(&mut self, most: Duration) -> bool {
        self.hand_gathered();
        self.hand(Job::Flush);
        let until = Instant::now() + most;
        let mut pending = self
            .shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        while *pending > 0 {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            pending = self
                .shared
                .done
                .wait_timeout(pending, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    /// How many bytes were left out, the disk having fallen too far behind.
    #[must_use]
    pub fn left_out(&self) -> u64 {
        self.shared.left_out.load(Ordering::Relaxed)
    }
}

impl Write for Behind {
    /// Gathered, and handed over once there is enough: never waits on the
    /// disk.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.gathered.extend_from_slice(buf);
        if self.gathered.len() >= GATHER {
            self.hand_gathered();
        }
        Ok(buf.len())
    }

    /// Hands over what is gathered and asks the file's thread to flush:
    /// never waits on the disk ([`Behind::settle`] does).
    fn flush(&mut self) -> io::Result<()> {
        self.hand_gathered();
        self.hand(Job::Flush);
        Ok(())
    }
}

impl Drop for Behind {
    /// What is gathered is handed over, and the file's thread ends once it
    /// has written everything: not waited on here.
    fn drop(&mut self) {
        self.hand_gathered();
        self.jobs = None;
    }
}

/// How many threads are still writing: each file's, and any other that
/// holds a [`Live`].
static LIVE: Mutex<usize> = Mutex::new(0);
/// Told each time one ends.
static ENDED: Condvar = Condvar::new();

/// A thread that writes files, counted while it lives so Hydra waits for it
/// before it exits ([`settle_all`]).
#[derive(Debug)]
pub struct Live(());

impl Live {
    /// Counted from now until dropped.
    #[must_use]
    pub fn new() -> Self {
        *LIVE.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Self(())
    }
}

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
        *live = live.saturating_sub(1);
        ENDED.notify_all();
    }
}

/// Wait, up to `most`, until every thread still writing files has ended.
/// Whether they all had in that time.
pub fn settle_all(most: Duration) -> bool {
    let until = Instant::now() + most;
    let mut live = LIVE.lock().unwrap_or_else(PoisonError::into_inner);
    while *live > 0 {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        live = ENDED
            .wait_timeout(live, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is written lands on the file, in order, once settled; a write
    /// never waits.
    #[test]
    fn what_is_written_lands_in_order_once_settled() {
        let dir = std::env::temp_dir().join(format!("hydra-behind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("made");
        let path = dir.join("file.log");
        let mut file = Behind::new(File::create(&path).expect("made"), "a test file");
        let mut wanted = Vec::new();
        for n in 0..5000 {
            let line = format!("line {n}\n");
            file.write_all(line.as_bytes()).expect("never refused");
            wanted.extend_from_slice(line.as_bytes());
        }
        assert!(file.settle(Duration::from_secs(10)), "settled");
        assert_eq!(std::fs::read(&path).expect("read"), wanted);
        assert_eq!(file.left_out(), 0);
        drop(file);
        assert!(settle_all(Duration::from_secs(10)), "its thread ended");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
