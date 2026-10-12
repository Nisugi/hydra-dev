//! A release's checksums, their signature checked against the release key,
//! and a release file checked against them.

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};

/// The checksums a release's signature holds for: each file's name, and its
/// SHA-256 in lowercase hex.
#[derive(Debug)]
pub(crate) struct Sums(Vec<(String, String)>);

impl Sums {
    /// `sums`, the checksums file as fetched, once `signature` holds for it
    /// under `key` and its signed comment is `Hydra <tag>`: an older
    /// release's signed checksums cannot stand in for this one's.
    ///
    /// # Errors
    ///
    /// The key or the signature cannot be read, the signature does not
    /// hold, or it names another release: why.
    pub(crate) fn checked(
        sums: &str,
        signature: &str,
        tag: &str,
        key: &str,
    ) -> Result<Self, String> {
        let key = PublicKey::from_base64(key)
            .map_err(|why| format!("The release key cannot be read: {why}"))?;
        let signature = Signature::decode(signature)
            .map_err(|why| format!("The checksums' signature cannot be read: {why}"))?;
        key.verify(sums.as_bytes(), &signature, false)
            .map_err(|why| format!("The checksums' signature does not hold: {why}"))?;
        let named = format!("Hydra {tag}");
        if signature.trusted_comment() != named {
            return Err(format!(
                "The checksums are signed for \"{}\", not {named}",
                signature.trusted_comment()
            ));
        }
        // `sha256sum` writes the hash, a space, and the name after a space
        // or, read as binary, a `*`.
        let listed = sums
            .lines()
            .filter_map(|line| {
                let (hash, name) = line.split_once(' ')?;
                let name = name.strip_prefix([' ', '*'])?;
                Some((name.to_owned(), hash.to_ascii_lowercase()))
            })
            .collect();
        Ok(Self(listed))
    }

    /// Whether `bytes`, the release file `name`, has the hash the checksums
    /// give it.
    ///
    /// # Errors
    ///
    /// The checksums do not list `name`, or its hash differs: why.
    pub(crate) fn check(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let Some((_, wanted)) = self.0.iter().find(|(listed, _)| listed == name) else {
            return Err(format!("The release's checksums do not list {name}"));
        };
        if hex(&Sha256::digest(bytes)) == *wanted {
            Ok(())
        } else {
            Err(format!(
                "{name} is not the file the release signed: its hash differs"
            ))
        }
    }
}

/// `bytes` in lowercase hex.
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|&byte| {
            [
                DIGITS[usize::from(byte >> 4)],
                DIGITS[usize::from(byte & 0xf)],
            ]
        })
        .map(char::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// The checksums of v0.1.0-beta.1 as the release published them.
    const RECORDED: &str = include_str!("../tests/fixtures/SHA256SUMS.txt");

    /// SHA-256 of `abc`, the standard's own example.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// A key of the test's own: its public half, as Hydra holds one, and a
    /// signer of text under a signed comment, as the release job signs.
    fn key() -> (String, impl Fn(&str, &str) -> String) {
        let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let public = pair.pk.to_base64();
        let sign = move |text: &str, comment: &str| {
            minisign::sign(
                Some(&pair.pk),
                &pair.sk,
                Cursor::new(text.as_bytes()),
                Some(comment),
                None,
            )
            .unwrap()
            .into_string()
        };
        (public, sign)
    }

    /// Signed under the key and naming the release, the checksums hold, and
    /// a file is checked against them: its own bytes pass, any other fail.
    #[test]
    fn a_file_is_checked_against_checksums_that_hold() {
        let (public, sign) = key();
        let sums = format!("{ABC}  hydra-windows-x86_64.zip\n");
        let signature = sign(&sums, "Hydra v0.1.0-beta.2");
        let checked = Sums::checked(&sums, &signature, "v0.1.0-beta.2", &public).unwrap();
        assert_eq!(checked.check("hydra-windows-x86_64.zip", b"abc"), Ok(()));
        assert!(checked.check("hydra-windows-x86_64.zip", b"abd").is_err());
        assert!(checked.check("hydra-linux-x86_64.tar.gz", b"abc").is_err());
    }

    /// The recorded checksums are read line by line: a file they list is
    /// checked against its hash, not taken as unlisted.
    #[test]
    fn the_recorded_checksums_are_read() {
        let (public, sign) = key();
        let signature = sign(RECORDED, "Hydra v0.1.0-beta.1");
        let checked = Sums::checked(RECORDED, &signature, "v0.1.0-beta.1", &public).unwrap();
        assert_eq!(checked.0.len(), 4);
        let said = checked
            .check("hydra-windows-x86_64.zip", b"not the zip")
            .unwrap_err();
        assert!(said.contains("hash differs"), "{said}");
    }

    /// A name read as binary, `*` before it, is read as the name.
    #[test]
    fn a_name_read_as_binary_is_read() {
        let (public, sign) = key();
        let sums = format!("{ABC} *hydra-windows-x86_64.zip\n");
        let signature = sign(&sums, "Hydra v0.1.0-beta.2");
        let checked = Sums::checked(&sums, &signature, "v0.1.0-beta.2", &public).unwrap();
        assert_eq!(checked.check("hydra-windows-x86_64.zip", b"abc"), Ok(()));
    }

    /// Signed by another key, the checksums are refused.
    #[test]
    fn another_keys_signature_is_refused() {
        let (public, _) = key();
        let (_, other) = key();
        let sums = format!("{ABC}  hydra-windows-x86_64.zip\n");
        let signature = other(&sums, "Hydra v0.1.0-beta.2");
        assert!(Sums::checked(&sums, &signature, "v0.1.0-beta.2", &public).is_err());
    }

    /// Checksums changed after they were signed are refused.
    #[test]
    fn checksums_changed_after_signing_are_refused() {
        let (public, sign) = key();
        let sums = format!("{ABC}  hydra-windows-x86_64.zip\n");
        let signature = sign(&sums, "Hydra v0.1.0-beta.2");
        let changed = sums.replace("ba78", "0000");
        let said = Sums::checked(&changed, &signature, "v0.1.0-beta.2", &public).unwrap_err();
        assert!(said.contains("does not hold"), "{said}");
    }

    /// An older release's checksums, signed and sound, are refused for a
    /// newer release: the signed comment names the one they were made for.
    #[test]
    fn checksums_signed_for_another_release_are_refused() {
        let (public, sign) = key();
        let sums = format!("{ABC}  hydra-windows-x86_64.zip\n");
        let signature = sign(&sums, "Hydra v0.1.0-beta.1");
        let said = Sums::checked(&sums, &signature, "v0.1.0-beta.2", &public).unwrap_err();
        assert!(said.contains("v0.1.0-beta.1"), "{said}");
    }

    /// A signature that is no signature is refused, not taken as one.
    #[test]
    fn a_signature_unread_is_refused() {
        let (public, _) = key();
        let sums = format!("{ABC}  hydra-windows-x86_64.zip\n");
        assert!(Sums::checked(&sums, "Not Found", "v0.1.0-beta.2", &public).is_err());
    }
}
