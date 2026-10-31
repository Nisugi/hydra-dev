//! The chunk kinds: which kind of chunk each sentence the game says is seen
//! in, learned from the chunks the readers know, so a chunk they do not know
//! can be sorted by what its sentences have been.
//!
//! A chunk is the game's answer to one thing ([`crate::player_log::feed::Cause`]).
//! The combat reader knows a fight, and the loot reader a search or a skin;
//! a chunk answering a command that is neither is known to be something
//! else, and so is one that tells a room. Each sentence of a chunk known is
//! counted under its kind ([`Kind`]); a chunk no reader knows is judged by
//! its sentences ([`Table::judge`]) and is not counted. A sentence is the
//! lookout's ([`hydra_lookout::key::sentence`]): each object a placeholder,
//! digits and spaces dropped.
//!
//! A sentence seen [`STRICT_SEEN`] times and in one kind's chunks
//! [`STRICT_SHARE`] of them is that kind's for sure: a chunk with one moves
//! where that kind's chunks go. Seen [`LOOSE_SEEN`] times and [`LOOSE_SHARE`]
//! of them, it is likely that kind's: a chunk with one is copied there, and
//! stays in the story too. A sentence sure or likely to be something else
//! keeps its chunk where it is, whatever else the chunk holds.
//!
//! The player's own word wins over what was counted: a line marked *Part of
//! this fight* or *Not part of this fight* puts its sentence in that kind
//! for sure ([`Mark`]), kept in [`MARKS`], a file to read. The counts are
//! kept in a file of their own for each game ([`path`]), hashes only, as
//! the lookout's are, and can be learned again from the recordings at any
//! time ([`learn`]); the marks are never learned over.

pub mod learn;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// The player's marks, in the data folder: one file for every game.
pub const MARKS: &str = "chunk_marks.toml";

/// How many chunks a sentence is seen in before it can move its chunk.
pub const STRICT_SEEN: u32 = 10;

/// The share of them in one kind's chunks for a sentence to move its chunk.
pub const STRICT_SHARE: f64 = 0.98;

/// How many chunks a sentence is seen in before it can copy its chunk.
pub const LOOSE_SEEN: u32 = 3;

/// The share of them in one kind's chunks for a sentence to copy its chunk.
pub const LOOSE_SHARE: f64 = 0.8;

/// The most sentences a table counts: a new one past it is not counted.
pub const MOST: usize = 250_000;

/// How often a table that has learned is written, at most.
const SAVE_EVERY: Duration = Duration::from_mins(2);

/// What a chunk was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A fight: an attack, or a fact of one.
    Fight,
    /// A creature searched or skinned.
    Loot,
    /// Something else the readers know: a command's answer that is neither,
    /// a room.
    Other,
}

/// What a sentence was seen in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Fights.
    pub fight: u32,
    /// Searches and skins.
    pub loot: u32,
    /// Anything else known.
    pub other: u32,
}

impl Tally {
    /// Every chunk it was seen in.
    #[must_use]
    pub const fn seen(&self) -> u32 {
        self.fight
            .saturating_add(self.loot)
            .saturating_add(self.other)
    }

    /// The kind it is seen in most, and how many times.
    #[must_use]
    pub const fn most(&self) -> (Kind, u32) {
        if self.fight >= self.loot && self.fight >= self.other {
            (Kind::Fight, self.fight)
        } else if self.loot >= self.other {
            (Kind::Loot, self.loot)
        } else {
            (Kind::Other, self.other)
        }
    }

    /// The kind it belongs to and how sure that is, when it is sure enough
    /// to say.
    #[must_use]
    pub fn kind(&self) -> Option<(Kind, Sure)> {
        let seen = self.seen();
        let (kind, count) = self.most();
        let share = f64::from(count) / f64::from(seen.max(1));
        if seen >= STRICT_SEEN && share >= STRICT_SHARE {
            Some((kind, Sure::Sure))
        } else if seen >= LOOSE_SEEN && share >= LOOSE_SHARE {
            Some((kind, Sure::Likely))
        } else {
            None
        }
    }

    fn add(&mut self, kind: Kind) {
        let count = match kind {
            Kind::Fight => &mut self.fight,
            Kind::Loot => &mut self.loot,
            Kind::Other => &mut self.other,
        };
        *count = count.saturating_add(1);
    }
}

/// How sure a sentence's kind is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sure {
    /// Likely: its chunk is copied.
    Likely,
    /// Sure: its chunk is moved.
    Sure,
}

/// What a chunk no reader knew was judged by its sentences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing sure enough, or a sentence of something else: it stays.
    Unknown,
    /// Likely this kind's: copied where its chunks go.
    Copy(Kind),
    /// Surely this kind's: moved where its chunks go.
    Move(Kind),
}

/// A line the player marked as part of a fight, or not.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    /// Its sentence, as the table keys it.
    pub sentence: String,
    /// What it is: a fight's, or something else's.
    pub kind: Kind,
    /// The line as it was shown.
    pub text: String,
    /// Whose story it was in, as the roster names a character.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub character: String,
    /// The player log it is in.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub log: String,
    /// When it arrived, as the player log stamps it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub at: String,
}

/// The marks file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marks {
    /// Each `[[mark]]`, oldest first.
    #[serde(default, rename = "mark")]
    pub marks: Vec<Mark>,
}

impl Marks {
    /// The marks in `dir`, the data folder; none when it has no file.
    ///
    /// # Errors
    ///
    /// The file there cannot be read, or is not a marks file.
    pub fn read(dir: &Path) -> Result<Self, String> {
        let path = dir.join(MARKS);
        match std::fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|why| format!("{}: {why}", path.display())),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(why) => Err(format!("{}: {why}", path.display())),
        }
    }

    /// The marks written to `dir`, the data folder.
    ///
    /// # Errors
    ///
    /// The file could not be written.
    pub fn write(&self, dir: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|why| why.to_string())?;
        hydra_lookout::file::write(&dir.join(MARKS), text.as_bytes())
    }

    /// Each sentence's kind, the last mark of it winning.
    fn kinds(&self) -> HashMap<u64, Kind> {
        self.marks
            .iter()
            .map(|mark| (hash(&mark.sentence), mark.kind))
            .collect()
    }
}

/// A sentence's key in the table.
#[must_use]
pub fn hash(sentence: &str) -> u64 {
    hydra_lookout::key::hash(hydra_lookout::key::SENTENCE, sentence)
}

/// The counts' file for `game` in `dir`.
#[must_use]
pub fn path(dir: &Path, game: &str) -> PathBuf {
    let game: String = game
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    dir.join(format!("chunk_kinds_{game}.bin"))
}

/// One game's table: the counts, and the player's marks over them.
#[derive(Debug)]
pub struct Table {
    tallies: HashMap<u64, Tally>,
    marks: HashMap<u64, Kind>,
    /// Where its counts are kept; `None`, nowhere.
    path: Option<PathBuf>,
    dirty: bool,
    saved: Instant,
    /// Its file was there and did not read: it is never written over.
    unread: bool,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            tallies: HashMap::new(),
            marks: HashMap::new(),
            path: None,
            dirty: false,
            saved: Instant::now(),
            unread: false,
        }
    }
}

impl Table {
    /// `game`'s table, its counts read from their file in `dir` and the
    /// marks from theirs. A file that does not read is said on standard
    /// error and left as it is.
    #[must_use]
    pub fn read(dir: &Path, game: &str) -> Self {
        let path = path(dir, game);
        let mut table = Self {
            path: Some(path.clone()),
            ..Self::default()
        };
        match std::fs::read(&path) {
            Ok(bytes) => match decode(&bytes) {
                Ok(tallies) => table.tallies = tallies,
                Err(why) => {
                    eprintln!("[hydra] chunk kinds: {}: {why}", path.display());
                    table.unread = true;
                }
            },
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(why) => {
                eprintln!("[hydra] chunk kinds: {}: {why}", path.display());
                table.unread = true;
            }
        }
        match Marks::read(dir) {
            Ok(marks) => table.marks = marks.kinds(),
            Err(why) => eprintln!("[hydra] chunk kinds: {why}"),
        }
        table
    }

    /// How many sentences it counts.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tallies.len()
    }

    /// Whether it counts none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tallies.is_empty()
    }

    /// What `sentence` was seen in.
    #[must_use]
    pub fn tally(&self, sentence: &str) -> Tally {
        self.tallies
            .get(&hash(sentence))
            .copied()
            .unwrap_or_default()
    }

    /// A chunk of `kind` with `sentences` in it, each counted once.
    pub fn learn(&mut self, sentences: &[String], kind: Kind) {
        let mut seen: Vec<u64> = sentences.iter().map(|sentence| hash(sentence)).collect();
        seen.sort_unstable();
        seen.dedup();
        for key in seen {
            let full = self.tallies.len() >= MOST;
            match self.tallies.get_mut(&key) {
                Some(tally) => tally.add(kind),
                None if !full => self.tallies.entry(key).or_default().add(kind),
                None => continue,
            }
            self.dirty = true;
        }
    }

    /// `sentence`'s kind, the player's mark first, and how sure it is.
    fn kind_of(&self, key: u64) -> Option<(Kind, Sure)> {
        if let Some(kind) = self.marks.get(&key) {
            return Some((*kind, Sure::Sure));
        }
        self.tallies.get(&key).and_then(Tally::kind)
    }

    /// What a chunk no reader knew, of `sentences`, was: the surest kind its
    /// sentences say, unless one is something else's or two kinds are said.
    #[must_use]
    pub fn judge(&self, sentences: &[String]) -> Verdict {
        let mut found: Option<(Kind, Sure)> = None;
        for sentence in sentences {
            let Some((kind, sure)) = self.kind_of(hash(sentence)) else {
                continue;
            };
            if kind == Kind::Other {
                return Verdict::Unknown;
            }
            found = match found {
                Some((had, _)) if had != kind => return Verdict::Unknown,
                Some((had, was)) => Some((had, was.max(sure))),
                None => Some((kind, sure)),
            };
        }
        match found {
            Some((kind, Sure::Sure)) => Verdict::Move(kind),
            Some((kind, Sure::Likely)) => Verdict::Copy(kind),
            None => Verdict::Unknown,
        }
    }

    /// The player marked `sentence` as `kind`'s: it is that kind's for
    /// sure from now on.
    pub fn mark(&mut self, sentence: &str, kind: Kind) {
        self.marks.insert(hash(sentence), kind);
    }

    /// The counts as their file holds them, and where.
    fn snapshot(&self) -> Option<(PathBuf, Vec<u8>)> {
        let path = self.path.clone().filter(|_| !self.unread)?;
        Some((path, encode(&self.tallies)))
    }

    /// Written now, when it has learned since it was last.
    ///
    /// # Errors
    ///
    /// The file could not be written.
    pub fn save(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let Some((path, bytes)) = self.snapshot() else {
            return Ok(());
        };
        self.dirty = false;
        self.saved = Instant::now();
        hydra_lookout::file::write(&path, &bytes)
    }

    /// Written on a thread of its own, when it has learned and was last
    /// written a while ago.
    pub fn save_now_and_then(&mut self) {
        if !self.dirty || self.saved.elapsed() < SAVE_EVERY {
            return;
        }
        let Some((path, bytes)) = self.snapshot() else {
            return;
        };
        self.dirty = false;
        self.saved = Instant::now();
        let spawned = std::thread::Builder::new()
            .name("hydra-chunk-kinds".to_owned())
            .spawn(move || {
                if let Err(why) = hydra_lookout::file::write(&path, &bytes) {
                    eprintln!("[hydra] chunk kinds: {why}");
                }
            });
        if let Err(why) = spawned {
            eprintln!("[hydra] chunk kinds: {why}");
        }
    }
}

/// The start of a counts file.
const MAGIC: &[u8; 8] = b"HYDRACK1";

/// `tallies` as their file holds them, in order, so the same counts are the
/// same file.
#[must_use]
fn encode(tallies: &HashMap<u64, Tally>) -> Vec<u8> {
    let mut sorted: Vec<(u64, Tally)> = tallies.iter().map(|(key, tally)| (*key, *tally)).collect();
    sorted.sort_unstable_by_key(|(key, _)| *key);
    let mut bytes = Vec::with_capacity(16 + sorted.len() * 20);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(
        &u64::try_from(sorted.len())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    for (key, tally) in sorted {
        bytes.extend_from_slice(&key.to_le_bytes());
        bytes.extend_from_slice(&tally.fight.to_le_bytes());
        bytes.extend_from_slice(&tally.loot.to_le_bytes());
        bytes.extend_from_slice(&tally.other.to_le_bytes());
    }
    bytes
}

/// The counts `bytes`, a file's, hold.
fn decode(bytes: &[u8]) -> Result<HashMap<u64, Tally>, String> {
    let rest = bytes
        .strip_prefix(MAGIC.as_slice())
        .ok_or_else(|| "not a chunk kinds file".to_owned())?;
    let (count, mut rest) = rest
        .split_first_chunk::<8>()
        .ok_or_else(|| "cut short".to_owned())?;
    let count = usize::try_from(u64::from_le_bytes(*count)).map_err(|why| why.to_string())?;
    if rest.len() != count.saturating_mul(20) {
        return Err("its length is not its count's".to_owned());
    }
    let mut tallies = HashMap::with_capacity(count);
    while let Some((one, after)) = rest.split_first_chunk::<20>() {
        let word = |from: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&one[from..from + 4]);
            u32::from_le_bytes(four)
        };
        let mut eight = [0u8; 8];
        eight.copy_from_slice(&one[..8]);
        tallies.insert(
            u64::from_le_bytes(eight),
            Tally {
                fight: word(8),
                loot: word(12),
                other: word(16),
            },
        );
        rest = after;
    }
    Ok(tallies)
}

/// A table shared by every session of its game.
pub type Shared = Arc<Mutex<Table>>;

/// The tables open, by their file: one a game.
static OPEN: Mutex<Vec<(PathBuf, Shared)>> = Mutex::new(Vec::new());

/// `game`'s table, kept in `dir`: the one already open, or read.
#[must_use]
pub fn open(dir: &Path, game: &str) -> Shared {
    let path = path(dir, game);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, shared)) = open.iter().find(|(at, _)| *at == path) {
        return Arc::clone(shared);
    }
    let shared = Arc::new(Mutex::new(Table::read(dir, game)));
    open.push((path, Arc::clone(&shared)));
    shared
}

/// `shared`, locked: a panic while it was held left it whole enough to go on.
pub fn lock(shared: &Shared) -> MutexGuard<'_, Table> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every table open written now, as Hydra ends: what was learned since the
/// last write is kept.
pub fn save_all() {
    let open: Vec<Shared> = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, shared)| Arc::clone(shared))
        .collect();
    for shared in open {
        if let Err(why) = lock(&shared).save() {
            eprintln!("[hydra] chunk kinds: {why}");
        }
    }
}

/// The player marked the line `text`, of `sentence`, `kind`'s: kept in the
/// marks file in `dir`, and taken by every table open at once.
///
/// # Errors
///
/// The marks file there cannot be read or written.
pub fn mark(dir: &Path, mark: Mark) -> Result<(), String> {
    let mut marks = Marks::read(dir)?;
    for shared in OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, shared)| Arc::clone(shared))
    {
        lock(&shared).mark(&mark.sentence, mark.kind);
    }
    marks.marks.push(mark);
    marks.write(dir)
}

/// A line's sentence, as the table keys it: `text` with each of `objects`
/// a placeholder.
#[must_use]
pub fn sentence(text: &str, objects: &[hydra_lookout::Object]) -> String {
    hydra_lookout::key::sentence(text, objects, None)
}

#[cfg(test)]
mod tests;
