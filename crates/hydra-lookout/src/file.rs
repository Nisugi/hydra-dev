//! The learned set on disk: `lookout_<game>.bin` in the data folder.
//!
//! Hashes alone, never the lines: a learned key is eight bytes, one still
//! learning thirteen. Little-endian throughout.
//!
//! ```text
//! "HYDRALK1"                      what the file is, and its version
//! u32 learned, then each u64
//! u32 learning, then each u64 key, u8 count, u32 day last come
//! ```
//!
//! Written to a file of its own and renamed over the old, so a write cut
//! off leaves the last one whole.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// What the file begins with: what it is, and its version.
const MAGIC: &[u8; 8] = b"HYDRALK1";

/// A key still learning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Learning {
    /// How many occasions it has come on.
    pub count: u8,
    /// The day it last came, counted from the epoch.
    pub day: u32,
}

/// The learned set's file for `game` in `dir`.
#[must_use]
pub fn path(dir: &Path, game: &str) -> PathBuf {
    let game: String = game
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    dir.join(format!("lookout_{game}.bin"))
}

/// `learned` and `learning` as the file writes them, in order, so the same
/// set is the same file.
#[must_use]
pub fn encode<S: std::hash::BuildHasher, T: std::hash::BuildHasher>(
    learned: &HashSet<u64, S>,
    learning: &HashMap<u64, Learning, T>,
) -> Vec<u8> {
    let mut learned: Vec<u64> = learned.iter().copied().collect();
    learned.sort_unstable();
    let mut learning: Vec<(u64, Learning)> = learning.iter().map(|(k, v)| (*k, *v)).collect();
    learning.sort_unstable_by_key(|(key, _)| *key);
    let mut bytes = Vec::with_capacity(16 + learned.len() * 8 + learning.len() * 13);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&length(learned.len()).to_le_bytes());
    for key in learned {
        bytes.extend_from_slice(&key.to_le_bytes());
    }
    bytes.extend_from_slice(&length(learning.len()).to_le_bytes());
    for (key, learning) in learning {
        bytes.extend_from_slice(&key.to_le_bytes());
        bytes.push(learning.count);
        bytes.extend_from_slice(&learning.day.to_le_bytes());
    }
    bytes
}

/// A count as the file writes it: a set too large for a u32 is never made.
fn length(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// What [`read`] gives: the learned keys, those still learning, and the
/// file's size.
pub type Read = (HashSet<u64>, HashMap<u64, Learning>, u64);

/// Why [`read`] gave no set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The file could not be read just now -- held open by another program,
    /// say. What it holds may be whole, so it is never written over.
    Held(String),
    /// The file was read and is not one this writes.
    Bad(String),
}

/// The set the file at `path` holds; `None` when there is no file.
///
/// # Errors
///
/// The file could not be read, or is not one this writes.
pub fn read(path: &Path) -> Result<Option<Read>, Unread> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Unread::Held(format!("{}: {e}", path.display()))),
    };
    decode(&bytes)
        .map(|(learned, learning)| Some((learned, learning, bytes.len() as u64)))
        .map_err(Unread::Bad)
}

/// `bytes`, as [`encode`] wrote them.
///
/// # Errors
///
/// They are not.
pub fn decode(bytes: &[u8]) -> Result<(HashSet<u64>, HashMap<u64, Learning>), String> {
    let mut at = Reader { bytes, at: 0 };
    if at.take(MAGIC.len())? != MAGIC {
        return Err("not a lookout file of this version".to_owned());
    }
    let learned_count = at.u32()?;
    let mut learned = HashSet::new();
    for _ in 0..learned_count {
        learned.insert(at.u64()?);
    }
    let learning_count = at.u32()?;
    let mut learning = HashMap::new();
    for _ in 0..learning_count {
        let key = at.u64()?;
        let count = at.take(1)?[0];
        let day = at.u32()?;
        learning.insert(key, Learning { count, day });
    }
    if at.at != bytes.len() {
        return Err("more after the set than the set".to_owned());
    }
    Ok((learned, learning))
}

/// Bytes read in order.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len());
        let Some(end) = end else {
            return Err("cut short".to_owned());
        };
        let taken = &self.bytes[self.at..end];
        self.at = end;
        Ok(taken)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let mut four = [0u8; 4];
        four.copy_from_slice(self.take(4)?);
        Ok(u32::from_le_bytes(four))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let mut eight = [0u8; 8];
        eight.copy_from_slice(self.take(8)?);
        Ok(u64::from_le_bytes(eight))
    }
}

/// Write `bytes` to `path`: to a file of this write's own beside it, then
/// renamed over it.
///
/// # Errors
///
/// The folder could not be made, or the file written or renamed.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    // A name of this write's own: two at once never rename each other's
    // half-written file into place.
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(said)?;
    }
    let write = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".{}-{write}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, bytes).map_err(said)?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        said(e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_reads_back_as_it_was_written() {
        let learned: HashSet<u64> = [3, 1, 2].into_iter().collect();
        let learning: HashMap<u64, Learning> = [(
            9,
            Learning {
                count: 2,
                day: 20_000,
            },
        )]
        .into_iter()
        .collect();
        let bytes = encode(&learned, &learning);
        assert_eq!(bytes.len(), 8 + 4 + 3 * 8 + 4 + 13);
        assert_eq!(decode(&bytes), Ok((learned, learning)));
    }

    #[test]
    fn a_file_cut_short_or_of_another_kind_is_refused() {
        let one: HashSet<u64> = [1].into_iter().collect();
        let bytes = encode(&one, &HashMap::new());
        assert!(decode(&bytes[..bytes.len() - 1]).is_err());
        assert!(decode(b"NOTLOOK!\0\0\0\0\0\0\0\0").is_err());
    }

    #[test]
    fn the_file_is_named_for_its_game() {
        assert_eq!(
            path(Path::new("data"), "Prime"),
            Path::new("data").join("lookout_prime.bin")
        );
    }
}
