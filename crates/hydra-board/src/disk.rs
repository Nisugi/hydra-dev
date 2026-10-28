//! Files the windows read, read off their thread: the window never waits
//! on the disk.
//!
//! A window asks for what a file makes -- a picture, the highlights, a
//! character's settings, its hotbars -- and is given what was last made of
//! it at once, or nothing yet the first time. One thread of Hydra's own
//! looks at the file's modification time, no oftener than once a second
//! for each, and makes it again when that has changed (or the file came or
//! went), then asks the windows to draw again. A disk that stalls -- a
//! drive busy with a build, say -- stalls that thread, never a frame.
//!
//! Each thing kept has a **generation**, counted up each time it is made
//! again, so a window that does something with it once a change comes (the
//! highlights set again, an outfit worked out again) can tell.
//!
//! Under test the reads are made at once, on the caller's thread, so a
//! test sees a file's contents as soon as it asks.

use std::any::Any;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// What to call when something new is made: whatever draws asks itself to
/// draw again.
pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// How often a kept file is looked at again.
pub const LOOK_AGAIN: Duration = Duration::from_secs(1);

/// What a file was made into.
type Made = Arc<dyn Any + Send + Sync>;

/// What makes a file into what is kept of it.
type Make = Box<dyn FnOnce(&Path) -> Option<Made> + Send>;

/// What is kept of one file: what was made of it, and when it was made.
#[derive(Clone)]
struct Entry {
    made: Option<Made>,
    generation: u64,
    /// The file's modification time when made; none when there was no file.
    modified: Option<SystemTime>,
    /// When it was last looked at; none while it never has been.
    looked: Option<Instant>,
    /// A look is waiting on the thread.
    busy: bool,
    /// Made again at the next look, changed or not.
    again: bool,
}

/// A look asked of the thread.
struct Job {
    key: String,
    /// When it was asked: when it counts as looked at.
    at: Instant,
    path: PathBuf,
    make: Make,
    repaint: Option<Repaint>,
}

#[derive(Default)]
struct State {
    kept: HashMap<String, Entry>,
    jobs: VecDeque<Job>,
}

/// The files the windows read, and the thread that reads them.
pub struct Disk {
    state: Mutex<State>,
    wake: Condvar,
    /// The looks made on the asker's thread: under test.
    inline: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Disk {
    /// Hydra's one, its thread started the first time it is asked for.
    pub fn hydras() -> &'static Arc<Self> {
        static DISK: OnceLock<Arc<Disk>> = OnceLock::new();
        DISK.get_or_init(|| Self::start(cfg!(any(test, feature = "inline"))))
    }

    /// A disk whose looks are made on its own thread, or on the asker's
    /// when `inline`.
    #[must_use]
    pub fn start(inline: bool) -> Arc<Self> {
        let disk = Arc::new(Self {
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
            inline,
        });
        if !inline {
            let worker = Arc::clone(&disk);
            let started = std::thread::Builder::new()
                .name("hydra-disk".to_owned())
                .spawn(move || hydra_mem::part(hydra_mem::Part::WindowThreads, || worker.run()));
            if started.is_err() {
                // No thread: every look is made by the asker, as under test.
                return Arc::new(Self {
                    state: Mutex::new(State::default()),
                    wake: Condvar::new(),
                    inline: true,
                });
            }
        }
        disk
    }

    /// What `make` makes of the file at `path`, kept under `key`, with its
    /// generation: at once what was last made, none before the first; the
    /// file looked at again, off the window's thread, when a second has
    /// passed. `repaint` is asked to draw again when something new is made.
    pub fn kept<T: Clone + Send + Sync + 'static>(
        &self,
        key: &str,
        path: &Path,
        repaint: Option<&Repaint>,
        make: impl FnOnce(&Path) -> Option<T> + Send + 'static,
    ) -> Option<(u64, T)> {
        self.kept_at(key, path, (Instant::now(), repaint), make)
    }

    /// [`Self::kept`], as if asked at `now`.
    pub fn kept_at<T: Clone + Send + Sync + 'static>(
        &self,
        key: &str,
        path: &Path,
        (now, repaint): (Instant, Option<&Repaint>),
        make: impl FnOnce(&Path) -> Option<T> + Send + 'static,
    ) -> Option<(u64, T)> {
        let job = {
            let mut state = lock(&self.state);
            let entry = state.kept.entry(key.to_owned()).or_insert(Entry {
                made: None,
                generation: 0,
                modified: None,
                looked: None,
                busy: false,
                again: false,
            });
            let due = !entry.busy
                && entry
                    .looked
                    .is_none_or(|looked| now.saturating_duration_since(looked) >= LOOK_AGAIN);
            let job = due.then(|| {
                entry.busy = true;
                Job {
                    key: key.to_owned(),
                    at: now,
                    path: path.to_owned(),
                    make: Box::new(move |path: &Path| {
                        make(path).map(|made| Arc::new(made) as Made)
                    }),
                    repaint: repaint.cloned(),
                }
            });
            match job {
                Some(job) if !self.inline => {
                    state.jobs.push_back(job);
                    self.wake.notify_one();
                    None
                }
                job => job,
            }
        };
        if let Some(job) = job {
            self.look(job);
        }
        let state = lock(&self.state);
        let entry = state.kept.get(key)?;
        let value = entry.made.as_ref()?.downcast_ref::<T>()?.clone();
        Some((entry.generation, value))
    }

    /// What is kept under `key` made again when next asked for, whether
    /// its file changed or not; what was made is given until then.
    pub fn look_again(&self, key: &str) {
        if let Some(entry) = lock(&self.state).kept.get_mut(key) {
            entry.looked = None;
            entry.again = true;
        }
    }

    /// What is kept under `key` made again at its next look, whether its
    /// file changed or not -- a folder whose files change inside, which
    /// its own time does not say -- the look coming once [`LOOK_AGAIN`] has
    /// passed, as every look does; [`Self::look_again`] brings the look
    /// forward as well, and asked every frame would look every frame.
    pub fn remake(&self, key: &str) {
        if let Some(entry) = lock(&self.state).kept.get_mut(key) {
            entry.again = true;
        }
    }

    /// Everything kept under a key `unwanted` says of let go, and any look
    /// at it waiting: what windows since closed made for themselves.
    pub fn forget_where(&self, unwanted: impl Fn(&str) -> bool) {
        let mut state = lock(&self.state);
        state.kept.retain(|key, _| !unwanted(key));
        state.jobs.retain(|job| !unwanted(&job.key));
    }

    /// Whether something has been made of what is kept under `key`: for a
    /// frontend's tests.
    #[doc(hidden)]
    #[must_use]
    pub fn made(&self, key: &str) -> bool {
        lock(&self.state)
            .kept
            .get(key)
            .is_some_and(|entry| entry.made.is_some())
    }

    /// Look at one file, and make it again when it changed.
    fn look(&self, job: Job) {
        let modified = std::fs::metadata(&job.path)
            .and_then(|meta| meta.modified())
            .ok();
        let first = lock(&self.state)
            .kept
            .get(&job.key)
            .is_none_or(|entry| entry.looked.is_none());
        let unchanged = !first
            && lock(&self.state)
                .kept
                .get(&job.key)
                .is_some_and(|entry| entry.modified == modified && !entry.again);
        let made = if unchanged {
            None
        } else {
            Some((job.make)(&job.path))
        };
        let mut state = lock(&self.state);
        if let Some(entry) = state.kept.get_mut(&job.key) {
            entry.busy = false;
            entry.again = false;
            entry.looked = Some(job.at);
            if let Some(made) = made {
                entry.made = made;
                entry.modified = modified;
                entry.generation += 1;
                drop(state);
                if let Some(repaint) = job.repaint {
                    repaint();
                }
            }
        }
    }

    /// The thread: each look asked, in turn.
    fn run(&self) {
        loop {
            let job = {
                let mut state = lock(&self.state);
                loop {
                    if let Some(job) = state.jobs.pop_front() {
                        break job;
                    }
                    state = self
                        .wake
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            };
            self.look(job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-disk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn text(path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    /// Off the asker's thread: nothing at first, then the file, made once
    /// until it changes.
    #[test]
    fn a_file_is_read_off_the_askers_thread_and_again_when_it_changes() {
        let dir = folder("thread");
        let path = dir.join("a.txt");
        std::fs::write(&path, "one").unwrap();
        let disk = Disk::start(false);
        let wait = |want: &str| {
            for _ in 0..200 {
                if let Some((generation, made)) = disk.kept("a", &path, None, text)
                    && made == want
                {
                    return generation;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("never read {want}");
        };
        assert_eq!(wait("one"), 1);
        // Changed: read again once a second has passed, the next generation.
        std::fs::write(&path, "two").unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        drop(file);
        std::thread::sleep(LOOK_AGAIN);
        assert_eq!(wait("two"), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Inline, as under test: the file at once; gone, made of nothing.
    /// `remake` asks for the next due look to make again, and no sooner:
    /// asked every frame, the looks still come once a second.
    #[test]
    fn a_remake_waits_for_the_next_due_look() {
        let dir = folder("remake");
        let path = dir.join("a.txt");
        std::fs::write(&path, "one").unwrap();
        let disk = Disk::start(true);
        let now = Instant::now();
        assert_eq!(
            disk.kept_at("a", &path, (now, None), text),
            Some((1, "one".to_owned()))
        );
        // The file's time unchanged: a look would not make it again.
        disk.remake("a");
        assert_eq!(
            disk.kept_at("a", &path, (now + Duration::from_millis(500), None), text),
            Some((1, "one".to_owned())),
            "not yet due"
        );
        assert_eq!(
            disk.kept_at("a", &path, (now + LOOK_AGAIN, None), text),
            Some((2, "one".to_owned())),
            "made again at the due look"
        );
        assert_eq!(
            disk.kept_at("a", &path, (now + LOOK_AGAIN * 2, None), text),
            Some((2, "one".to_owned())),
            "and once"
        );
    }

    #[test]
    fn inline_a_file_is_read_at_once_and_its_going_is_seen() {
        let dir = folder("inline");
        let path = dir.join("a.txt");
        std::fs::write(&path, "one").unwrap();
        let disk = Disk::start(true);
        assert_eq!(
            disk.kept("a", &path, None, text),
            Some((1, "one".to_owned()))
        );
        // Asked again within the second: what was made, not looked at.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            disk.kept("a", &path, None, text),
            Some((1, "one".to_owned()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
