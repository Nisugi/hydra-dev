//! The pairing: a secret kept in the data folder, which a device must say
//! before the page's socket answers it. It is in the address the hub shows,
//! after the `#`, which a browser never sends to a server; the page keeps
//! it, so a device pairs once. A new secret is made only when there is
//! none, so a device stays paired from one run to the next.

use std::path::Path;

/// The file the pairing is kept in, in the data folder.
pub const FILE: &str = "web.token";

/// How long a pairing is, in hex digits: 32 random bytes.
const LENGTH: usize = 64;

/// The pairing kept in `data`, made and kept first when there is none.
///
/// # Errors
///
/// Why there is none: the system gave no randomness, or the file could not
/// be read or written.
pub fn pairing(data: &Path) -> Result<String, String> {
    let path = data.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(kept) if is_pairing(kept.trim()) => return Ok(kept.trim().to_owned()),
        Ok(_) => {}
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(format!("{} cannot be read: {why}", path.display())),
    }
    let made = new_pairing()?;
    std::fs::create_dir_all(data)
        .and_then(|()| std::fs::write(&path, &made))
        .map_err(|why| format!("{} cannot be written: {why}", path.display()))?;
    Ok(made)
}

/// Whether `text` is a pairing as made here.
fn is_pairing(text: &str) -> bool {
    text.len() == LENGTH && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A new pairing: 32 random bytes, as hex.
fn new_pairing() -> Result<String, String> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut bytes = [0_u8; LENGTH / 2];
    getrandom::fill(&mut bytes).map_err(|why| why.to_string())?;
    Ok(bytes
        .iter()
        .fold(String::with_capacity(LENGTH), |mut hex, b| {
            hex.push(char::from(HEX[usize::from(b >> 4)]));
            hex.push(char::from(HEX[usize::from(b & 0xf)]));
            hex
        }))
}

/// Whether `said` is `pairing`, compared in the same time whatever it
/// says, so the time taken tells nothing of how much of it was right.
#[must_use]
pub fn matches(said: &str, pairing: &str) -> bool {
    said.len() == pairing.len()
        && said
            .bytes()
            .zip(pairing.bytes())
            .fold(0_u8, |differ, (a, b)| differ | (a ^ b))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made once and kept: a second run reads the same pairing.
    #[test]
    fn a_pairing_is_made_once_and_kept() {
        let data = std::env::temp_dir().join(format!("hydra-web-pairing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let made = pairing(&data).expect("made");
        assert!(is_pairing(&made), "{made}");
        assert_eq!(pairing(&data).expect("read"), made);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn only_the_whole_pairing_matches() {
        let pairing = "ab".repeat(32);
        assert!(matches(&pairing, &pairing));
        assert!(!matches(&pairing[..62], &pairing));
        assert!(!matches(&"ac".repeat(32), &pairing));
        assert!(!matches("", &pairing));
    }
}
