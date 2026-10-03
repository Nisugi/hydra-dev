//! Writing a file Hydra keeps -- a character's facts, the learned menu
//! dictionary, a layout, a doll's calibrated picture -- so it is never left
//! half written, and naming a character's file.
//!
//! Blueprint: Cena's `cena-session/src/store.rs`, its `save_json`,
//! `save_bytes`, `safe_component` and `character_path`. Here rather than in
//! `hydra-gui`, where it was first, since the session keeps files too.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// Each file a change has been made to, by path: the right to read it,
/// change it and write it back ([`changing`]).
static CHANGING: Mutex<BTreeMap<PathBuf, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());

/// Run `change` -- a read of the file at `path`, a change, and its write --
/// with no other change to that file in this process made meanwhile: two
/// settings changed at once must not each read the file, and the second
/// write lose the first change. A lock per file; **not reentrant**.
pub fn changing<T>(path: &Path, change: impl FnOnce() -> T) -> T {
    let file = {
        let mut files = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(files.entry(path.to_owned()).or_default())
    };
    // A panic while it was held left the file whole: the rename is the only
    // write, and it is atomic.
    let _held = file.lock().unwrap_or_else(PoisonError::into_inner);
    change()
}

/// Write `value` to `path` in `dir` as JSON, atomically ([`save_bytes`]).
///
/// # Errors
///
/// The value cannot be written as JSON, the directory cannot be created, or
/// the file cannot be written or renamed.
pub fn save_json<T: serde::Serialize>(dir: &Path, path: &Path, value: &T) -> io::Result<()> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    save_bytes(dir, path, text.as_bytes())
}

/// Write `bytes` to `path` in `dir`, atomically: to a temp file of this
/// write's own, synced, then renamed over `path`. Two writes of one file at
/// once never rename each other's half-written temp into place.
///
/// # Errors
///
/// The directory cannot be created, or the file cannot be written or
/// renamed.
pub fn save_bytes(dir: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let extension = path
        .extension()
        .map_or_else(String::new, |ext| ext.to_string_lossy().into_owned());
    // One thread writes one file at a time, so the process and the thread
    // name this write among any made at once.
    let thread = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::thread::current().id().hash(&mut hasher);
        hasher.finish()
    };
    let temp = path.with_extension(format!("{extension}.{}-{thread:x}.tmp", std::process::id()));
    // Synced before the rename: the rename alone survives a crash, not a
    // power loss, which could leave a valid name over an empty file.
    let mut file = fs::File::create(&temp)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })?;
    // std cannot open a directory for syncing on Windows, where NTFS
    // journals the rename itself.
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}

/// A name from the wire as one path component: its ASCII letters and
/// digits, **lowercased**, so `Ashryn` and `ASHRYN` are one file on every
/// platform. Character names are alphanumeric, so filtering loses nothing.
#[must_use]
pub fn safe_component(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// `<dir>/<instance>_<character><suffix>`; `None` when either half has
/// nothing a filename can carry, rather than two such characters sharing one
/// file.
#[must_use]
pub fn character_path(
    dir: &Path,
    instance: &str,
    character: &str,
    suffix: &str,
) -> Option<PathBuf> {
    let instance = safe_component(instance);
    let character = safe_component(character);
    if instance.is_empty() || character.is_empty() {
        return None;
    }
    Some(dir.join(format!("{instance}_{character}{suffix}")))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    /// A change to a file waits for one being made to it; a change to
    /// another file does not wait.
    #[test]
    fn a_change_waits_for_one_to_the_same_file_only() {
        let (same, other) = (
            Path::new("store-test-waits/same.toml"),
            Path::new("store-test-waits/other.toml"),
        );
        let (tell, told) = mpsc::channel();
        let (waiting, elsewhere) = changing(same, || {
            let waiting = {
                let tell = tell.clone();
                std::thread::spawn(move || changing(same, || tell.send("same")))
            };
            let elsewhere = std::thread::spawn(move || changing(other, || tell.send("other")));
            assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok("other"));
            assert!(
                told.recv_timeout(Duration::from_millis(200)).is_err(),
                "the same file's change waits"
            );
            (waiting, elsewhere)
        });
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok("same"));
        assert!(waiting.join().is_ok_and(|sent| sent.is_ok()));
        assert!(elsewhere.join().is_ok_and(|sent| sent.is_ok()));
    }

    #[test]
    fn a_file_is_written_whole_and_written_over() {
        let dir = std::env::temp_dir().join(format!("hydra-store-{}", std::process::id()));
        let path = dir.join("kept.json");
        save_json(&dir, &path, &vec![1, 2]).unwrap();
        save_json(&dir, &path, &vec![3]).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(serde_json::from_str::<Vec<u32>>(&text).unwrap(), [3]);
        let left: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert_eq!(left.len(), 1, "no temp file left behind");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_characters_file_is_named_by_instance_and_name_in_any_case() {
        let dir = Path::new("data");
        assert_eq!(
            character_path(dir, "Prime", "Ashryn", ".json"),
            Some(dir.join("prime_ashryn.json"))
        );
        assert_eq!(
            character_path(dir, "prime", "ASHRYN", ".json"),
            character_path(dir, "Prime", "Ashryn", ".json")
        );
        assert_eq!(character_path(dir, "", "Ashryn", ".json"), None);
        assert_eq!(character_path(dir, "Prime", "--", ".json"), None);
    }
}
