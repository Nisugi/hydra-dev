//! The highlights every character's story looks through, shared between the
//! window, which reads the file when it changes, and each character's feed,
//! which builds its own from them; and the desk that plays their sounds and
//! shows their notifications, and what Hydra calls attention to beside them:
//! an Ebon Gate merchant opening, told once however many characters hear it.
//!
//! The feed runs whether the character's window is open or not, so a
//! character nobody is watching still sounds.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use hydra_ui::highlight::{Compiled, HighlightFile, Matcher};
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
    /// The highlights as last built, and the generation they are: held
    /// by the characters' matchers alone, so with no character left they
    /// go.
    compiled: Mutex<Option<(u64, Weak<Compiled>)>>,
    desk: OnceLock<Desk>,
    /// The window's volume, a percent, which every sound is scaled by.
    volume: AtomicU8,
    /// Until when what the highlights call for is let go of rather than
    /// done: the text a phone catches up on as it wakes.
    hushed_until: Mutex<Option<Instant>>,
    /// How many terminals are covered by work mode: above none, and with
    /// no window open, a sound or a notification would give the game away
    /// at a desk, so the desk is not called.
    covered: AtomicUsize,
    /// Whether an Ebon Gate merchant opening shows a banner in each
    /// character's window: Hydra's General page's.
    merchant_banners: AtomicBool,
    /// Whether it is told by a notification from the computer, once.
    merchant_notices: AtomicBool,
    /// The calls made once for every character: each one's key, and until
    /// when another by it is let go of.
    once: Mutex<Vec<(Instant, String)>>,
    /// The data folder, whose `push.json` says the phones a highlight's
    /// push goes to: set as the highlights are first read.
    data: OnceLock<PathBuf>,
    /// Held across one change's read, edit and setting: two changes at once
    /// each start from what the other left, and neither is lost.
    changing: Mutex<()>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            generation: AtomicU64::default(),
            file: Mutex::default(),
            compiled: Mutex::default(),
            desk: OnceLock::new(),
            volume: AtomicU8::new(100),
            hushed_until: Mutex::default(),
            covered: AtomicUsize::new(0),
            merchant_banners: AtomicBool::new(true),
            merchant_notices: AtomicBool::new(true),
            once: Mutex::default(),
            data: OnceLock::new(),
            changing: Mutex::default(),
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
    /// The data folder, for a highlight's push to phone; none before the
    /// highlights are first read.
    #[must_use]
    pub fn data(&self) -> Option<&Path> {
        self.0.data.get().map(PathBuf::as_path)
    }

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
        let said = {
            let _one_at_a_time = self
                .0
                .changing
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut file = (*self.file()).clone();
            let said = change(&mut file)?;
            self.set(file);
            said
        };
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
    /// generation they are. Every character's are of the one built set: a
    /// highlight several characters have is held once.
    pub fn for_character(&self, character: &str) -> (u64, Arc<Matcher>) {
        let generation = self.generation();
        let compiled = {
            let mut kept = self
                .0
                .compiled
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let built = kept
                .as_ref()
                .filter(|(of, _)| *of == generation)
                .and_then(|(_, compiled)| compiled.upgrade());
            built.unwrap_or_else(|| {
                let compiled = Arc::new(Compiled::new(&self.file()).0);
                *kept = Some((generation, Arc::downgrade(&compiled)));
                compiled
            })
        };
        (generation, Arc::new(compiled.matcher(character)))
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

    /// Every sound from now at `volume` percent of its own loudness:
    /// Hydra's General page's.
    pub fn set_volume(&self, volume: u8) {
        self.0.volume.store(volume.min(100), Ordering::Relaxed);
    }

    /// What the highlights call for, sends, sounds and rumbles alike, let
    /// go of for `long` from now: the text that comes as a phone wakes is
    /// shown, and nothing it says is done twice or late.
    pub fn hush_for(&self, long: Duration) {
        *self
            .0
            .hushed_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + long);
    }

    /// A terminal is covered by work mode.
    pub fn cover(&self) {
        self.0.covered.fetch_add(1, Ordering::Relaxed);
    }

    /// A terminal covered by work mode is uncovered, or gone.
    pub fn uncover(&self) {
        let _ = self
            .0
            .covered
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                Some(n.saturating_sub(1))
            });
    }

    /// How many terminals are covered by work mode.
    #[must_use]
    pub fn covered(&self) -> usize {
        self.0.covered.load(Ordering::Relaxed)
    }

    /// Whether what the highlights call for is let go of now.
    #[must_use]
    pub fn hushed(&self) -> bool {
        self.0
            .hushed_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|until| Instant::now() < until)
    }

    /// Whether an Ebon Gate merchant opening shows a banner in each
    /// character's window, and a notification from the computer: the Window
    /// page's. Both are on until set.
    pub fn set_merchants(&self, banners: bool, notices: bool) {
        self.0.merchant_banners.store(banners, Ordering::Relaxed);
        self.0.merchant_notices.store(notices, Ordering::Relaxed);
    }

    /// Whether a merchant opening shows a banner in each character's window.
    #[must_use]
    pub fn merchant_banners(&self) -> bool {
        self.0.merchant_banners.load(Ordering::Relaxed)
    }

    /// Whether a merchant opening is told by a notification from the
    /// computer.
    #[must_use]
    pub fn merchant_notices(&self) -> bool {
        self.0.merchant_notices.load(Ordering::Relaxed)
    }

    /// `character` called for `call`, unless a call by `key` was made in the
    /// last `within`, for this character or another: one thing the game
    /// tells every character, called for once. Whether it was made.
    pub fn call_once(&self, key: &str, within: Duration, character: &str, call: Call) -> bool {
        let now = Instant::now();
        {
            let mut once = self.0.once.lock().unwrap_or_else(PoisonError::into_inner);
            once.retain(|(until, _)| *until > now);
            if once.iter().any(|(_, made)| made == key) {
                return false;
            }
            once.push((now + within, key.to_owned()));
        }
        self.call(character, call);
        true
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
        set_read(read, highlights)
    }
}

/// The highlights file in `dir`, the data folder, set into `highlights`
/// once, before any character starts: a Hydra without a window reads it
/// here or not at all; a window reads it again as it changes
/// ([`Watched::read_again`]). What to tell the player, as a read says it.
#[must_use]
pub fn load(dir: &Path, highlights: &Highlights) -> Option<String> {
    let _ = highlights.0.data.set(dir.to_owned());
    set_read(HighlightFile::load(dir), highlights)
}

/// `read`, the highlights file as it came, set into `highlights`: what to
/// tell the player, why it did not read, or which highlights cannot be
/// used.
fn set_read(read: Result<HighlightFile, String>, highlights: &Highlights) -> Option<String> {
    match read {
        Ok(file) => {
            let problems = Matcher::check(&file);
            highlights.set(file);
            (!problems.is_empty()).then(|| {
                let more = problems.len().saturating_sub(3);
                format!(
                    "{} trigger(s) not used: {}{}",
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
        Err(why) => Some(format!("The triggers were not read: {why}")),
    }
}

#[cfg(test)]
mod tests {
    /// Terminals covered are counted up and down, never below none.
    #[test]
    fn covered_terminals_are_counted() {
        let highlights = super::Highlights::default();
        assert_eq!(highlights.covered(), 0);
        highlights.cover();
        highlights.cover();
        assert_eq!(highlights.covered(), 2);
        highlights.uncover();
        highlights.uncover();
        highlights.uncover();
        assert_eq!(highlights.covered(), 0);
    }

    use super::*;

    /// Changes made at once from two places each keep the other's: the
    /// highlights every story looks through hold both.
    #[test]
    fn changes_at_once_lose_neither() {
        let dir =
            std::env::temp_dir().join(format!("hydra-highlights-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the folder");
        for round in 0..50 {
            let highlights = Highlights::default();
            let threads: Vec<_> = ["a", "b"]
                .into_iter()
                .map(|name| {
                    let (highlights, dir) = (highlights.clone(), dir.clone());
                    std::thread::spawn(move || {
                        highlights
                            .change(&dir, move |file| {
                                // Long enough between the read and the setting
                                // for the other to come in, unguarded.
                                std::thread::sleep(std::time::Duration::from_millis(1));
                                file.rules
                                    .insert(name.to_owned(), hydra_ui::highlight::Rule::default());
                                Ok(String::new())
                            })
                            .expect("changed");
                    })
                })
                .collect();
            for thread in threads {
                thread.join().expect("ran");
            }
            assert_eq!(highlights.file().rules.len(), 2, "round {round}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every character's highlights are of one built set, each character's
    /// its own of it; held only while a character holds it; built again
    /// once the file changes.
    #[test]
    fn every_character_shares_one_built_set() {
        use hydra_ui::StyledRun;
        use hydra_ui::highlight::Rule;

        let highlights = Highlights::default();
        let mut file = HighlightFile::default();
        file.rules.insert(
            "everyone's".to_owned(),
            Rule {
                text: Some("kobold".to_owned()),
                color: Some("#ff0000".to_owned()),
                ..Rule::default()
            },
        );
        file.rules.insert(
            "Ashryn's".to_owned(),
            Rule {
                text: Some("Ashryn".to_owned()),
                color: Some("#00ff00".to_owned()),
                characters: vec!["Ashryn".to_owned()],
                ..Rule::default()
            },
        );
        highlights.set(file.clone());
        let held = || {
            highlights
                .0
                .compiled
                .lock()
                .unwrap()
                .as_ref()
                .map_or(0, |(_, compiled)| compiled.strong_count())
        };
        let coloured = |matcher: &Matcher, line: &str| {
            matcher
                .respond(&[StyledRun::plain(line)])
                .runs
                .iter()
                .any(|run| run.color.is_some())
        };

        let (_, ashryn) = highlights.for_character("GS3:Ashryn");
        let (_, dicate) = highlights.for_character("GS3:Dicate");
        assert_eq!(held(), 2, "one set, both characters'");
        assert!(coloured(&ashryn, "a kobold") && coloured(&dicate, "a kobold"));
        assert!(coloured(&ashryn, "Ashryn waves."));
        assert!(!coloured(&dicate, "Ashryn waves."), "Ashryn's own");

        drop((ashryn, dicate));
        assert_eq!(held(), 0, "let go with the characters");

        highlights.set(file);
        let (generation, _ashryn) = highlights.for_character("GS3:Ashryn");
        assert_eq!(generation, 2);
        assert_eq!(held(), 1, "built again for the new file");
    }

    /// What the highlights call for is done but for while they are hushed.
    #[test]
    fn the_highlights_are_hushed_for_as_long_as_asked() {
        let highlights = Highlights::default();
        assert!(!highlights.hushed());
        highlights.hush_for(Duration::from_mins(1));
        assert!(highlights.hushed());
        highlights.hush_for(Duration::ZERO);
        assert!(!highlights.hushed(), "a hush runs out");
    }

    /// A call made once for every character is made by the first to ask,
    /// and let go of for the others until its time is up.
    #[test]
    fn a_call_once_is_made_once() {
        let highlights = Highlights::default();
        let call = || Call {
            name: "Ebon Gate merchant".to_owned(),
            sound: None,
            volume: None,
            notify: Some("Open!".to_owned()),
            push: None,
            speak: None,
            rumble: None,
        };
        let minute = Duration::from_mins(1);
        assert!(highlights.call_once("tinker", minute, "Ashryn", call()));
        assert!(
            !highlights.call_once("tinker", minute, "Dicate", call()),
            "told already"
        );
        assert!(
            highlights.call_once("baker", minute, "Dicate", call()),
            "another"
        );
        assert!(highlights.call_once("cook", Duration::ZERO, "Ashryn", call()));
        assert!(
            highlights.call_once("cook", Duration::ZERO, "Dicate", call()),
            "its time was up"
        );
    }

    /// Merchants' banners and notices are on until Hydra's General page
    /// says.
    #[test]
    fn merchants_are_told_until_switched_off() {
        let highlights = Highlights::default();
        assert!(highlights.merchant_banners() && highlights.merchant_notices());
        highlights.set_merchants(false, true);
        assert!(!highlights.merchant_banners());
        assert!(highlights.merchant_notices());
    }
}
