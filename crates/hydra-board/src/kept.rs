//! Where each character's files are kept, and a file that would not read
//! kept aside rather than written over.

use std::path::{Path, PathBuf};

/// The file at `path` moved beside itself when it is there and does not
/// read as this build's: the layout's, the preset library's and the tracked
/// effects'.
///
/// # Errors
///
/// It could not be read, or moved; or one kept aside already is in the way.
pub fn keep_unread(path: &Path, reads: impl Fn(&str) -> bool) -> std::io::Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(why) => return Err(why),
    };
    if reads(&text) {
        return Ok(());
    }
    let aside = unread(path);
    if aside.exists() {
        return Err(std::io::Error::other(format!(
            "{} cannot be read, and neither could the one kept as {}: move one away",
            path.display(),
            aside.display()
        )));
    }
    std::fs::rename(path, aside)
}

/// Where a layout that could not be read is kept: `prime_nisugi.json.unread`.
#[must_use]
pub fn unread(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".unread");
    PathBuf::from(name)
}

/// `character`'s layout file on `instance`, `prime_nisugi.json`, or under
/// its name alone with no instance: each in lower case, letters and digits
/// only, so the same character is one file on every filesystem (the
/// character store's lesson: one file on NTFS was two on ext4).
#[must_use]
pub fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    let clean = |words: &str| -> String {
        words
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    match instance {
        Some(instance) => dir.join(format!("{}_{}.json", clean(instance), clean(character))),
        None => dir.join(format!("{}.json", clean(character))),
    }
}
