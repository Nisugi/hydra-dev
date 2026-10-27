//! The lookout: every line the game says that Hydra has not learned yet.
//!
//! A GM's script check is something out of the ordinary that asks for an
//! answer. No pattern describes it: it is a line never seen before. So the
//! lookout learns what is routine, and every line it has not learned goes
//! to the `lookout` stream. Once the routine is learned the stream is all
//! but silent, and a new line stands out. Nothing is ever sent to the game.
//!
//! # How a line is judged
//!
//! Cheapest test first ([`Lookout::judge`]):
//!
//! 1. A resolution stat at or over the floor -- an `AS: +12000` no
//!    character reaches -- is always shown, marked ([`Verdict::Stat`]).
//! 2. Left out: a stream the lookout does not read, a room's description,
//!    and a line the ignore list takes.
//! 3. The **sentence**: the line with each game object in it a placeholder
//!    and every one of Hydra's characters taken out, its digits and spaces
//!    dropped ([`key::sentence`]). Not learned, it is new.
//! 4. Each **object** in it, by its words ([`key::object`]). Not learned,
//!    it is new.
//! 5. The line is shown when its sentence or any object in it is new.
//!
//! A sentence or an object is learned after it has come on
//! [`Settings::occasions`] occasions. The same line heard by several of
//! Hydra's characters within [`Settings::window`] seconds is one occasion:
//! a group of five must not learn a line the first time it comes.
//!
//! # One set for a game's characters
//!
//! Every character of one game shares one set ([`open`]), kept in the data
//! folder in a file of its own, `lookout_<game>.bin` ([`mod@file`]): a hash of
//! each learned key, and of each still learning its count and the day it
//! last came. One still learning that has not come in
//! [`Settings::forget_days`] days is dropped, which keeps the file small.
//!
//! - [`key`]: a line's sentence and objects as keys, and their hashes.
//! - [`settings`]: `lookout.toml`, the player's choices.
//! - [`mod@file`]: the learned set on disk.

pub mod file;
pub mod key;
pub mod settings;

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub use settings::{FILE, Settings};

/// The stream the lookout's lines are shown in.
pub const STREAM: &str = "lookout";

/// The preset a line the lookout showed takes where it is marked: in the
/// story when the player asks, and always where its stat is absurd.
pub const PRESET: &str = "lookout";

/// How often the learned set is written while it changes.
pub const SAVE_EVERY: Duration = Duration::from_mins(5);

/// How many of the lines it showed it remembers, for a forget or an
/// always to name.
const RECENT: usize = 64;

/// The streams it reads: the story and what the game sends beside it that
/// a person could say or do. Channels (`thoughts`), logons, the room's
/// readouts and Hydra's own lines are left out.
const READ: [&str; 5] = ["main", "speech", "whisper", "familiar", "death"];

/// One line of the game's, as the lookout reads it.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    /// The stream the game sent it to, `main` for the story.
    pub stream: &'a str,
    /// Its text.
    pub text: &'a str,
    /// Where it names a game object, by byte, with the object's noun.
    pub objects: &'a [Object],
    /// It is a room's description, or begins with one.
    pub room: bool,
}

/// A game object a line names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    /// Where, in the line's text, by byte.
    pub at: Range<usize>,
    /// The noun a command would name it by.
    pub noun: String,
}

/// What the lookout made of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Learned, or left out: not shown.
    Quiet,
    /// New: shown.
    New,
    /// A resolution stat at or over the floor: shown, marked.
    Stat,
}

impl Verdict {
    /// Whether the line is shown.
    #[must_use]
    pub const fn shown(self) -> bool {
        !matches!(self, Self::Quiet)
    }
}

/// A line it showed, kept for a forget or an always to name.
#[derive(Clone, Debug)]
struct Shown {
    /// Whose it was.
    who: String,
    /// Its text.
    text: String,
    /// Its sentence's key, written.
    sentence: String,
    /// Its objects' keys, written.
    objects: Vec<String>,
}

/// How many it has learned and is learning, for the counts the player is
/// shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Keys learned: sentences and objects.
    pub learned: usize,
    /// Keys still learning.
    pub learning: usize,
    /// The file's size as last written, in bytes.
    pub bytes: u64,
}

/// One game's learned set, and the player's choices.
#[derive(Debug)]
pub struct Lookout {
    /// The data folder.
    dir: PathBuf,
    /// The game it is for: `prime`, `test`.
    game: String,
    settings: Settings,
    /// The ignore list, built as one search.
    ignore: Option<regex::RegexSet>,
    /// The sentences always shown, by hash.
    always: HashSet<u64>,
    /// The resolution fields, for the stat floor.
    stat: Option<regex::Regex>,
    /// Every learned key's hash.
    learned: HashSet<u64>,
    /// Each key still learning: its count, and the day it last came.
    learning: HashMap<u64, file::Learning>,
    /// When each key last counted, and whose line it was: an occasion's
    /// copies, heard by Hydra's other characters, are not counted again.
    last: HashMap<u64, (f64, u64)>,
    /// Hydra's characters, by name, taken out of a line.
    own: Vec<String>,
    /// [`Self::own`] as one pattern.
    own_pattern: Option<regex::Regex>,
    /// The lines it showed lately, newest last.
    recent: VecDeque<Shown>,
    /// It has changed since it was written.
    dirty: bool,
    /// When it was last written, or read.
    saved: Instant,
    /// The file's size as last written.
    bytes: u64,
    /// Its file was there and could not be read: it judges nothing and
    /// writes nothing, so the set on disk is never lost.
    unread: bool,
    /// How many snapshots of it have been taken: a write of an older one
    /// never goes over a newer.
    taken: u64,
}

/// One game's lookout, shared by its characters' sessions.
pub type Shared = Arc<Mutex<Lookout>>;

/// The lookouts open, by their file: one a game, for every session of it.
static OPEN: Mutex<Vec<(PathBuf, Shared)>> = Mutex::new(Vec::new());

/// `game`'s lookout, its learned set kept in `dir`: the one already open, or
/// read from its file. A file that does not read is set aside and the
/// lookout starts fresh, and says so on standard error.
#[must_use]
pub fn open(dir: &Path, game: &str) -> Shared {
    let path = file::path(dir, game);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, shared)) = open.iter().find(|(at, _)| *at == path) {
        return Arc::clone(shared);
    }
    let shared = Arc::new(Mutex::new(Lookout::read(dir, game)));
    open.push((path, Arc::clone(&shared)));
    shared
}

/// Every lookout open.
fn opened() -> Vec<Shared> {
    OPEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, shared)| Arc::clone(shared))
        .collect()
}

/// `shared`, locked: a panic while it was held left it whole enough to go on.
pub fn lock(shared: &Shared) -> MutexGuard<'_, Lookout> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Read `lookout.toml` again into every lookout open: the player changed it.
pub fn reload(dir: &Path) {
    let settings = Settings::read(dir).unwrap_or_default();
    for shared in opened() {
        lock(&shared).set(settings.clone());
    }
}

/// How much each lookout open has learned, by its game, in the order they
/// were opened.
#[must_use]
pub fn counts_all() -> Vec<(String, Counts)> {
    opened()
        .iter()
        .map(|shared| {
            let lookout = lock(shared);
            (lookout.game.clone(), lookout.counts())
        })
        .collect()
}

/// Write every lookout open that has changed, now, on this thread: as
/// Hydra exits.
pub fn save_all() {
    for shared in opened() {
        let mut lookout = lock(&shared);
        if lookout.dirty
            && let Err(why) = lookout.write()
        {
            eprintln!("[hydra] lookout: {why}");
        }
    }
}

impl Lookout {
    /// A lookout for `game` that has learned nothing, `settings` its
    /// choices, kept in `dir`.
    #[must_use]
    pub fn new(dir: &Path, game: &str, settings: Settings) -> Self {
        let mut lookout = Self {
            dir: dir.to_owned(),
            game: game.to_owned(),
            settings: Settings::default(),
            ignore: None,
            always: HashSet::new(),
            stat: stat_pattern(),
            learned: HashSet::new(),
            learning: HashMap::new(),
            last: HashMap::new(),
            own: Vec::new(),
            own_pattern: None,
            recent: VecDeque::new(),
            dirty: false,
            saved: Instant::now(),
            bytes: 0,
            unread: false,
            taken: 0,
        };
        lookout.set(settings);
        lookout
    }

    /// `game`'s lookout as its file in `dir` and `lookout.toml` have it.
    fn read(dir: &Path, game: &str) -> Self {
        let settings = match Settings::read(dir) {
            Ok(settings) => settings,
            Err(why) => {
                eprintln!("[hydra] lookout: {why}; its choices are the defaults");
                Settings::default()
            }
        };
        let mut lookout = Self::new(dir, game, settings);
        match file::read(&file::path(dir, game)) {
            Ok(Some((learned, learning, bytes))) => {
                lookout.learned = learned;
                lookout.learning = learning;
                lookout.bytes = bytes;
            }
            Ok(None) => {}
            Err(file::Unread::Held(why)) => {
                // What the file holds is not known: the lookout stays quiet
                // this session, and never writes over it.
                lookout.unread = true;
                eprintln!("[hydra] lookout: {why}; the lookout is off until Hydra starts again");
            }
            Err(file::Unread::Bad(why)) => {
                let path = file::path(dir, game);
                let aside = path.with_extension("bin.bad");
                let _ = std::fs::rename(&path, &aside);
                eprintln!(
                    "[hydra] lookout: {} does not read ({why}); set aside as {}, and learning starts again",
                    path.display(),
                    aside.display()
                );
            }
        }
        lookout
    }

    /// Its choices.
    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Take `settings` as its choices from now on.
    pub fn set(&mut self, settings: Settings) {
        // Each pattern on its own first, so one that does not read is named
        // and left out, not the whole list lost.
        let readable: Vec<String> = settings
            .ignore_list()
            .iter()
            .map(|pattern| hydra_model::pattern::ascii(pattern))
            .filter(|pattern| match regex::Regex::new(pattern) {
                Ok(_) => true,
                Err(why) => {
                    eprintln!(
                        "[hydra] lookout: the ignore pattern `{pattern}` does not read: {why}"
                    );
                    false
                }
            })
            .collect();
        self.ignore = regex::RegexSet::new(&readable).ok();
        self.always = settings
            .always
            .iter()
            .map(|written| key::hash(key::SENTENCE, written))
            .collect();
        self.settings = settings;
    }

    /// The game it is for.
    #[must_use]
    pub fn game(&self) -> &str {
        &self.game
    }

    /// How many it has learned and is learning.
    #[must_use]
    pub fn counts(&self) -> Counts {
        Counts {
            learned: self.learned.len(),
            learning: self.learning.len(),
            bytes: self.bytes,
        }
    }

    /// `name` is one of Hydra's characters: taken out of every line.
    pub fn own(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() || self.own.iter().any(|own| own.eq_ignore_ascii_case(name)) {
            return;
        }
        self.own.push(name.to_owned());
        let names: Vec<String> = self.own.iter().map(|own| regex::escape(own)).collect();
        self.own_pattern = regex::Regex::new(&format!(r"(?i)\b(?:{})\b", names.join("|"))).ok();
    }

    /// Whether `who`'s lines are read: the player can turn a character off.
    #[must_use]
    pub fn reads(&self, who: &str) -> bool {
        !self.settings.paused && !self.settings.is_off(who)
    }

    /// What `line`, `who`'s, heard at `now` -- seconds since the epoch --
    /// is. Learned from unless `who` is not read; shown only when `quiet`
    /// is not set, as in the minute after a login.
    pub fn judge(&mut self, who: &str, line: &Line<'_>, now: f64, quiet: bool) -> Verdict {
        if self.unread || !self.reads(who) {
            return Verdict::Quiet;
        }
        let text = line.text.trim_end();
        if text.trim().is_empty() {
            return Verdict::Quiet;
        }
        if self.absurd(text) {
            return if quiet { Verdict::Quiet } else { Verdict::Stat };
        }
        if !READ.contains(&line.stream) || line.room {
            return Verdict::Quiet;
        }
        if self
            .ignore
            .as_ref()
            .is_some_and(|ignore| ignore.is_match(text))
        {
            return Verdict::Quiet;
        }
        let objects: Vec<&Object> = line
            .objects
            .iter()
            .filter(|object| !self.is_own(&object.noun))
            .collect();
        let sentence = key::sentence(text, line.objects, self.own_pattern.as_ref());
        let objects: Vec<String> = objects
            .iter()
            .filter_map(|object| text.get(object.at.clone()))
            .map(key::object)
            .filter(|object| !object.is_empty())
            .collect();
        let whose = key::hash(key::OBJECT, who);
        let day = day_of(now);
        let mut new = self.always.contains(&key::hash(key::SENTENCE, &sentence));
        new |= self.count(key::hash(key::SENTENCE, &sentence), whose, now, day);
        for object in &objects {
            new |= self.count(key::hash(key::OBJECT, object), whose, now, day);
        }
        if !new || quiet {
            return Verdict::Quiet;
        }
        if self.recent.len() == RECENT {
            self.recent.pop_front();
        }
        self.recent.push_back(Shown {
            who: who.to_owned(),
            text: text.trim().to_owned(),
            sentence,
            objects,
        });
        Verdict::New
    }

    /// Whether `noun` is one of Hydra's characters.
    fn is_own(&self, noun: &str) -> bool {
        self.own.iter().any(|own| own.eq_ignore_ascii_case(noun))
    }

    /// Whether `text` gives a resolution stat at or over the floor.
    fn absurd(&self, text: &str) -> bool {
        if !text.contains(':') {
            return false;
        }
        let Some(stat) = &self.stat else {
            return false;
        };
        let floor = self.settings.stat_floor;
        stat.captures_iter(text).any(|caught| {
            caught
                .get(1)
                .and_then(|value| value.as_str().parse::<i64>().ok())
                .is_some_and(|value| value.abs() >= floor)
        })
    }

    /// One coming of `key`, `whose` line, at `now` on `day`: whether it was
    /// not learned. Counted unless another of Hydra's characters' line
    /// counted it within the window; learned at its last occasion.
    fn count(&mut self, key: u64, whose: u64, now: f64, day: u32) -> bool {
        if self.learned.contains(&key) {
            return false;
        }
        let window = self.settings.window;
        let copy = self
            .last
            .get(&key)
            .is_some_and(|&(at, who)| who != whose && (0.0..window).contains(&(now - at)));
        if copy {
            return true;
        }
        self.last.insert(key, (now, whose));
        if self.last.len() > 4096 {
            self.last.retain(|_, (at, _)| now - *at < window);
        }
        let learning = self
            .learning
            .entry(key)
            .or_insert(file::Learning { count: 0, day });
        learning.count = learning.count.saturating_add(1);
        learning.day = day;
        if learning.count >= self.settings.occasions {
            self.learning.remove(&key);
            self.learned.insert(key);
            self.last.remove(&key);
        }
        self.dirty = true;
        true
    }

    /// The newest line it showed of `who`'s that holds `words`, whatever
    /// their case; the newest of all when `words` is empty.
    fn find(&self, who: &str, words: &str) -> Option<&Shown> {
        let words = words.trim().to_lowercase();
        self.recent.iter().rev().find(|shown| {
            shown.who.eq_ignore_ascii_case(who)
                && (words.is_empty() || shown.text.to_lowercase().contains(&words))
        })
    }

    /// Learn now the newest line it showed of `who`'s that holds `words`
    /// (the newest of all when none), its sentence and its objects: it is
    /// not shown again. The line, when there was one.
    pub fn forget(&mut self, who: &str, words: &str) -> Option<String> {
        let shown = self.find(who, words)?.clone();
        for (kind, written) in std::iter::once((key::SENTENCE, &shown.sentence))
            .chain(shown.objects.iter().map(|object| (key::OBJECT, object)))
        {
            let hash = key::hash(kind, written);
            self.learning.remove(&hash);
            self.learned.insert(hash);
        }
        self.recent
            .retain(|recent| recent.sentence != shown.sentence);
        self.dirty = true;
        Some(shown.text)
    }

    /// The sentence of the newest line it showed of `who`'s that holds
    /// `words` (the newest of all when none), to be shown always: added to
    /// `lookout.toml`'s `always`. The line, when there was one.
    ///
    /// # Errors
    ///
    /// The file could not be written.
    pub fn always(&mut self, who: &str, words: &str) -> Result<Option<String>, String> {
        let Some(shown) = self.find(who, words).cloned() else {
            return Ok(None);
        };
        let mut settings = self.settings.clone();
        if !settings.always.contains(&shown.sentence) {
            settings.always.push(shown.sentence.clone());
        }
        settings.write(&self.dir)?;
        let hash = key::hash(key::SENTENCE, &shown.sentence);
        self.learned.remove(&hash);
        self.set(settings);
        Ok(Some(shown.text))
    }

    /// Forget everything learned: the lookout starts again.
    pub fn clear(&mut self) {
        self.learned.clear();
        self.learning.clear();
        self.last.clear();
        self.recent.clear();
        self.dirty = true;
    }

    /// Write it, on another thread, when it has changed and was last
    /// written [`SAVE_EVERY`] ago.
    pub fn save_now_and_then(&mut self) {
        if self.unread || !self.dirty || self.saved.elapsed() < SAVE_EVERY {
            return;
        }
        let (path, bytes, taken) = self.snapshot();
        self.dirty = false;
        self.saved = Instant::now();
        self.bytes = bytes.len() as u64;
        let spawned = std::thread::Builder::new()
            .name("hydra-lookout".to_owned())
            .spawn(move || {
                if let Err(why) = write_newest(&path, &bytes, taken) {
                    eprintln!("[hydra] lookout: {why}");
                }
            });
        if let Err(why) = spawned {
            eprintln!("[hydra] lookout: no thread to write on: {why}");
        }
    }

    /// Write it now, on this thread.
    ///
    /// # Errors
    ///
    /// The file could not be written.
    pub fn write(&mut self) -> Result<(), String> {
        if self.unread {
            return Err(format!(
                "{} could not be read, so it is not written over",
                file::path(&self.dir, &self.game).display()
            ));
        }
        let (path, bytes, taken) = self.snapshot();
        write_newest(&path, &bytes, taken)?;
        self.dirty = false;
        self.saved = Instant::now();
        self.bytes = bytes.len() as u64;
        Ok(())
    }

    /// Its file's path and bytes, and which snapshot they are, the keys
    /// still learning that have not come in [`Settings::forget_days`]
    /// dropped first.
    fn snapshot(&mut self) -> (PathBuf, Vec<u8>, u64) {
        let today = day_of(now_seconds());
        let keep = self.settings.forget_days;
        if keep > 0 {
            self.learning
                .retain(|_, learning| today.saturating_sub(learning.day) <= keep);
        }
        self.taken += 1;
        (
            file::path(&self.dir, &self.game),
            file::encode(&self.learned, &self.learning),
            self.taken,
        )
    }
}

/// The newest snapshot written of each file, by its path: writes are made
/// one at a time, and one older than what is written is let go.
static WRITTEN: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

/// `bytes`, snapshot `taken` of the file at `path`, written unless a newer
/// one already is: a write left to a thread can finish after the one made
/// as Hydra exits.
fn write_newest(path: &Path, bytes: &[u8], taken: u64) -> Result<(), String> {
    let mut written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    let newest = written.iter_mut().find(|(at, _)| at == path);
    if newest.as_ref().is_some_and(|(_, newest)| *newest >= taken) {
        return Ok(());
    }
    file::write(path, bytes)?;
    match newest {
        Some((_, newest)) => *newest = taken,
        None => written.push((path.to_owned(), taken)),
    }
    Ok(())
}

/// The resolution fields a script check could carry an absurd value in.
/// Field by field: silver, ids and experience are often four digits and
/// more, so a bare run of digits would take ordinary lines.
fn stat_pattern() -> Option<regex::Regex> {
    hydra_model::pattern::compile(r"\b(?:AS|DS|CS|TD|UAF|UDF|AvD|CvA)\s*:\s*([+-]?\d+)").ok()
}

/// Seconds since the epoch, now.
#[must_use]
pub fn now_seconds() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |since| since.as_secs_f64())
}

/// The day `seconds` since the epoch falls in, counted from the epoch.
#[must_use]
pub fn day_of(seconds: f64) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "days since 1970 fit a u32 for eleven million years; a time before it is day 0"
    )]
    let day = (seconds / 86_400.0).max(0.0) as u32;
    day
}

#[cfg(test)]
mod tests;
