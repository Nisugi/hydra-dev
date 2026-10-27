//! What a phone keeps as its own -- its buttons, its wheel, how its page is
//! laid out -- copied to this computer and back, so another phone, or the
//! same one on the phone's own Hydra, can take it up. Each kind is one JSON
//! file in the data folder's `phone/`, written as the page sends it and
//! read back as it asks; the page shows when each side last changed, and
//! the player chooses the direction. Nothing is copied unasked.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// What may be kept, each its own file.
pub const KINDS: [&str; 3] = ["buttons", "wheel", "ui"];

/// The folder in the data folder.
const FOLDER: &str = "phone";

/// The most a kind's file may be, in bytes.
const MOST: usize = 256 * 1024;

/// The file for `kind`; `None` for a kind that is not kept.
fn file(data: &Path, kind: &str) -> Option<PathBuf> {
    KINDS
        .contains(&kind)
        .then(|| data.join(FOLDER).join(format!("{kind}.json")))
}

/// What this computer keeps as `kind`, and when it last changed, as
/// seconds since the epoch; `None` for nothing kept.
#[must_use]
pub fn kept(data: &Path, kind: &str) -> Option<(String, u64)> {
    let path = file(data, kind)?;
    let text = std::fs::read_to_string(&path).ok()?;
    let changed = std::fs::metadata(&path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs());
    Some((text, changed))
}

/// Keep `text` as `kind` on this computer, once it reads as JSON.
///
/// # Errors
///
/// A kind that is not kept, text that is too long or is not JSON, or a
/// file that could not be written: why.
pub fn keep(data: &Path, kind: &str, text: &str) -> Result<String, String> {
    let path = file(data, kind).ok_or_else(|| format!("Nothing is kept as {kind}."))?;
    if text.len() > MOST {
        return Err(format!("The {kind} are too big to keep."));
    }
    serde_json::from_str::<serde_json::Value>(text)
        .map_err(|why| format!("The {kind} do not read: {why}"))?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|why| format!("{} cannot be made: {why}", folder.display()))?;
    }
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    hydra_session::store::save_bytes(folder, &path, text.as_bytes())
        .map_err(|why| format!("{} cannot be written: {why}", path.display()))?;
    Ok(format!("The {kind} are kept on this computer."))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kind is kept as sent and read back with when; what is not JSON, too
    /// big, or of no kind is refused.
    #[test]
    fn a_kind_is_kept_and_read_back_and_the_rest_refused() {
        let data = std::env::temp_dir().join(format!("hydra-phone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        assert_eq!(kept(&data, "buttons"), None);
        keep(&data, "buttons", r#"{"version":1,"groups":[]}"#).unwrap();
        let (text, changed) = kept(&data, "buttons").unwrap();
        assert_eq!(text, r#"{"version":1,"groups":[]}"#);
        assert!(changed > 0);
        assert!(keep(&data, "buttons", "{not json").is_err());
        assert!(keep(&data, "passwords", "{}").is_err(), "no such kind");
        assert!(
            keep(&data, "wheel", &"x".repeat(MOST + 1)).is_err(),
            "too big"
        );
        assert_eq!(kept(&data, "passwords"), None);
        let _ = std::fs::remove_dir_all(&data);
    }
}
