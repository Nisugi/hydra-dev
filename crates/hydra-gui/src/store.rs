//! Writing a file the windows keep -- a layout, the tracked effects, a
//! doll's calibrated picture -- so it is never left half written.
//!
//! Blueprint: Cena's `cena-session/src/store.rs`, its `save_json`,
//! `save_text` and `save_bytes`.

use std::fs;
use std::io;
use std::path::Path;

/// Write `value` to `path` in `dir` as JSON, atomically ([`save_bytes`]).
///
/// # Errors
///
/// The value cannot be written as JSON, the directory cannot be created, or
/// the file cannot be written or renamed.
pub(crate) fn save_json<T: serde::Serialize>(dir: &Path, path: &Path, value: &T) -> io::Result<()> {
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
pub(crate) fn save_bytes(dir: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
