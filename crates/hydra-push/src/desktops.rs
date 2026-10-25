//! The desktops that may push: each one's token, given at `/register`, kept
//! only as its SHA-256 in `desktops.json` in the state folder.
//!
//! A token is 32 random bytes in hex. Only its hash is written, so the
//! file, read, lets no one push.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

/// The file, in the state folder.
pub const FILE: &str = "desktops.json";

/// How many desktops are kept at most.
pub const MOST: usize = 10_000;

/// The desktops, by their token's hash.
#[derive(Debug, Default)]
pub struct Desktops {
    path: PathBuf,
    known: BTreeMap<String, Known>,
}

/// One desktop, as kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    /// When it registered, in seconds since the epoch.
    pub made: u64,
}

/// `bytes` in lowercase hex.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

impl Desktops {
    /// The desktops kept in `state`; none, when there is no file yet.
    ///
    /// # Errors
    ///
    /// The file is there and does not read.
    pub fn open(state: &Path) -> Result<Self, String> {
        let path = state.join(FILE);
        let known = match std::fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).map_err(|why| format!("{}: {why}", path.display()))?
            }
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(why) => return Err(format!("{}: {why}", path.display())),
        };
        Ok(Self { path, known })
    }

    /// A new desktop's token, kept.
    ///
    /// # Errors
    ///
    /// No randomness, too many desktops, or the file could not be written.
    pub fn register(&mut self, unix: u64) -> Result<String, String> {
        if self.known.len() >= MOST {
            return Err("no more desktops are taken".to_owned());
        }
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|why| why.to_string())?;
        let token = hex(&bytes);
        self.known.insert(hash(&token), Known { made: unix });
        self.save()?;
        Ok(token)
    }

    /// Whether `token` is a desktop's.
    #[must_use]
    pub fn knows(&self, token: &str) -> bool {
        self.known.contains_key(&hash(token))
    }

    /// `token` forgotten; whether it was known.
    ///
    /// # Errors
    ///
    /// The file could not be written.
    pub fn forget(&mut self, token: &str) -> Result<bool, String> {
        if self.known.remove(&hash(token)).is_none() {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// Written whole to a file beside it, then renamed over it.
    fn save(&self) -> Result<(), String> {
        let said = |why: std::io::Error| format!("{}: {why}", self.path.display());
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(said)?;
        }
        let text = serde_json::to_string_pretty(&self.known).map_err(|why| why.to_string())?;
        let temp = self.path.with_extension("json.tmp");
        std::fs::write(&temp, text).map_err(said)?;
        std::fs::rename(&temp, &self.path).map_err(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_desktop_registers_is_known_and_is_forgotten() {
        let dir = std::env::temp_dir().join(format!("hydra-push-desktops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut desktops = Desktops::open(&dir).expect("none yet");
        let token = desktops.register(1).expect("registered");
        assert_eq!(token.len(), 64);
        assert!(desktops.knows(&token));
        assert!(!desktops.knows("someone else's"));
        let written = std::fs::read_to_string(dir.join(FILE)).expect("written");
        assert!(!written.contains(&token), "only its hash is kept");
        let again = Desktops::open(&dir).expect("read back");
        assert!(again.knows(&token));
        let mut again = again;
        assert_eq!(again.forget(&token), Ok(true));
        assert!(!Desktops::open(&dir).expect("read back").knows(&token));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
