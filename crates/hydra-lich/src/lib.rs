//! The player's own Lich, run behind Hydra: the relay (plan step 8).
//!
//! Hydra keeps each character's game connection; Lich, one process per
//! character that wants it, takes Hydra as its game. This crate starts that
//! process and carries between it and the session's [`LichDoor`]
//! (`hydra_session::lich`), which it holds and never the handle.
//!
//! [`LichDoor`]: hydra_session::lich::LichDoor

pub mod child;
pub mod relay;

use std::path::{Path, PathBuf};

pub use relay::{Ended, Launch, run};

/// The player's Ruby: `ruby` on the `PATH`, else the newest under Lich's
/// Windows install, `C:\Ruby4Lich5`. `None` when there is neither.
///
/// Blueprint: Cena's `cena-agent/src/scripts/runner.rs`, `find_ruby`.
#[must_use]
pub fn find_ruby() -> Option<PathBuf> {
    let name = if cfg!(windows) { "ruby.exe" } else { "ruby" };
    let on_path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    });
    on_path.or_else(|| lich_install(Path::new(r"C:\Ruby4Lich5"), name))
}

/// `<root>\<version>\bin\<name>`, the highest version first.
fn lich_install(root: &Path, name: &str) -> Option<PathBuf> {
    let mut versions: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|version| version.join("bin").join(name).is_file())
        .map(|version| {
            let number = version
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| {
                    n.split('.')
                        .map(|part| part.parse::<u32>().unwrap_or(0))
                        .collect()
                })
                .unwrap_or_default();
            (number, version)
        })
        .collect();
    versions.sort();
    versions
        .pop()
        .map(|(_, version)| version.join("bin").join(name))
}

/// A new secret: 32 random bytes, as hex.
///
/// # Errors
///
/// When the system gives no randomness.
pub fn new_token() -> Result<String, String> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().fold(String::with_capacity(64), |mut hex, b| {
        hex.push(char::from(HEX[usize::from(b >> 4)]));
        hex.push(char::from(HEX[usize::from(b & 0xf)]));
        hex
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_ruby_lich_installed_is_found() {
        let root = std::env::temp_dir().join(format!("hydra-ruby-{}", std::process::id()));
        for version in ["3.4.9", "4.0.3", "4.0.10"] {
            let bin = root.join(version).join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("ruby.exe"), "").unwrap();
        }
        assert_eq!(
            lich_install(&root, "ruby.exe"),
            Some(root.join("4.0.10").join("bin").join("ruby.exe"))
        );
        assert_eq!(lich_install(&root.join("none"), "ruby.exe"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_token_is_new_each_time() {
        let (one, two) = (new_token().unwrap(), new_token().unwrap());
        assert_eq!(one.len(), 64);
        assert!(one.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(one, two);
    }
}
