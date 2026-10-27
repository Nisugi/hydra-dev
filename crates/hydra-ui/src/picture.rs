//! Where a picture placed in the story may come from: what a `<sagaImage
//! src=>` may lead to, decided before anything is fetched or read.
//!
//! Three sources are taken:
//!
//! - **An `https://` address**, on any host. Plain `http` is not: what a
//!   script shows the player is not sent in the clear.
//! - **A data URI** of one of the four kinds a frontend draws,
//!   `data:image/png;base64,...` (or `jpeg`, `gif`, `webp`): a script's
//!   picture carried in the line itself.
//! - **A file in the player's pictures folder**, or a folder inside it:
//!   named from that folder (`pumpkin.png`, `ebon/pumpkin.png`), or by a
//!   path or `file:` address that lies inside it. Nothing outside the folder
//!   is read, and no file at all while no folder is set.
//!
//! The rule here is on the name alone. A link inside the folder that leads
//! out of it is caught where the file is read, by its real path
//! ([`within`]).

use std::path::{Component, Path, PathBuf};

/// The kinds of picture a data URI may carry.
pub const KINDS: [&str; 4] = ["png", "jpeg", "gif", "webp"];

/// Where a picture comes from, once its `src` is taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// An `https://` address, as written.
    Https(String),
    /// A data URI's picture: its kind (one of [`KINDS`]), and its bytes as
    /// base64, whitespace taken out.
    Data {
        /// `png`, `jpeg`, `gif` or `webp`.
        kind: &'static str,
        /// The picture, as base64.
        base64: String,
    },
    /// A file in the pictures folder: its whole path.
    File(PathBuf),
}

/// Where `src` leads, with `folder` the player's pictures folder, if one is
/// set; or why it is not taken, in words for the player.
///
/// # Errors
///
/// Why the picture is not shown: an address that is not `https`, a data URI
/// of another kind, a file outside the folder, or a file with no folder set.
pub fn source(src: &str, folder: Option<&Path>) -> Result<Source, String> {
    let src = src.trim();
    if src.is_empty() {
        return Err("it names no picture".to_owned());
    }
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("https://") {
        if src.len() == "https://".len() || src.contains(char::is_whitespace) {
            return Err(format!("{src} is not an address"));
        }
        return Ok(Source::Https(src.to_owned()));
    }
    if lower.starts_with("data:") {
        return data(src);
    }
    if lower.starts_with("file:") {
        let path = src["file:".len()..].trim_start_matches('/');
        return file(&from_file_address(path), folder);
    }
    if let Some((scheme, _)) = src.split_once(':')
        && scheme.len() > 1
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return Err(format!(
            "a picture comes from an https address, a data URI or the pictures folder, not {scheme}:"
        ));
    }
    file(Path::new(src), folder)
}

/// A `file:` address's path: `C:/x` on Windows as written, `/x` elsewhere.
fn from_file_address(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path)
    } else {
        PathBuf::from(format!("/{path}"))
    }
}

/// A data URI's picture, when it is one of [`KINDS`] in base64.
fn data(src: &str) -> Result<Source, String> {
    let Some((head, body)) = src.split_once(',') else {
        return Err("the data URI has no picture".to_owned());
    };
    let head = head.to_ascii_lowercase();
    let kind = head
        .strip_prefix("data:image/")
        .and_then(|rest| rest.strip_suffix(";base64"))
        .and_then(|kind| KINDS.into_iter().find(|known| *known == kind));
    let Some(kind) = kind else {
        return Err(format!(
            "a data URI's picture is a base64 {}, not {head}",
            KINDS.join(", ")
        ));
    };
    let base64: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    if base64.is_empty()
        || !base64
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
    {
        return Err("the data URI's picture is not base64".to_owned());
    }
    Ok(Source::Data { kind, base64 })
}

/// `path`, a file in `folder`: named from it, or a whole path inside it.
fn file(path: &Path, folder: Option<&Path>) -> Result<Source, String> {
    let Some(folder) = folder else {
        return Err("no pictures folder is set, so no file is shown".to_owned());
    };
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(format!(
            "{} leads out of the pictures folder",
            path.display()
        ));
    }
    let whole = if path.has_root() || path.is_absolute() {
        path.to_path_buf()
    } else {
        folder.join(path)
    };
    if !lies_in(&whole, folder) {
        return Err(format!("{} is not in the pictures folder", path.display()));
    }
    Ok(Source::File(whole))
}

/// Whether `path` lies in `folder` by name: its parts begin with the
/// folder's, compared without regard to case on Windows, where names are.
fn lies_in(path: &Path, folder: &Path) -> bool {
    let parts = |path: &Path| -> Vec<String> {
        path.components()
            .filter(|part| *part != Component::CurDir)
            .map(|part| {
                let name = part.as_os_str().to_string_lossy().into_owned();
                if cfg!(windows) {
                    name.to_lowercase()
                } else {
                    name
                }
            })
            .collect()
    };
    let (path, folder) = (parts(path), parts(folder));
    path.len() > folder.len() && path.starts_with(&folder)
}

/// Which of [`KINDS`] `bytes` are, by how each kind's file begins; `None`
/// for any other.
#[must_use]
pub fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Whether the file at `path`, read, is in `folder` by their real paths:
/// a link inside the folder leading out of it is not.
#[must_use]
pub fn within(path: &Path, folder: &Path) -> bool {
    // A path on another machine is not looked up unless the folder is on
    // that same share: looking it up would reach out to that machine, which
    // on Windows offers it the player's sign-in.
    if share(path).is_some_and(|its| share(folder).as_ref() != Some(&its)) {
        return false;
    }
    match (std::fs::canonicalize(path), std::fs::canonicalize(folder)) {
        (Ok(path), Ok(folder)) => path.starts_with(&folder) && path != folder,
        _ => false,
    }
}

/// The machine and share `path` is on, lowercased, when it names one:
/// `\\host\share\...` or its `\\?\UNC\` form; `None` for a path on
/// this machine.
fn share(path: &Path) -> Option<String> {
    use std::path::{Component, Prefix};
    match path.components().next()? {
        Component::Prefix(prefix) => match prefix.kind() {
            Prefix::UNC(host, share) | Prefix::VerbatimUNC(host, share) => Some(format!(
                "{}\\{}",
                host.to_string_lossy().to_lowercase(),
                share.to_string_lossy().to_lowercase()
            )),
            Prefix::DeviceNS(_) => Some(String::new()),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file on another machine is not looked up for a folder on this one.
    #[cfg(windows)]
    #[test]
    fn a_path_on_another_machine_is_not_within_a_local_folder() {
        assert!(!within(
            Path::new(r"\elsewhere\share\a.png"),
            Path::new(r"C:\Pictures")
        ));
        assert_eq!(
            share(Path::new(r"\Host\Share\a.png")),
            share(Path::new(r"\host\share"))
        );
        assert_eq!(share(Path::new(r"C:\Pictures\a.png")), None);
    }

    fn folder() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\Pictures\Hydra")
        } else {
            PathBuf::from("/home/me/pictures")
        }
    }

    /// An https address is taken as written; plain http and other schemes
    /// are not.
    #[test]
    fn an_https_address_is_taken() {
        assert_eq!(
            source(" https://example.com/a.png ", None),
            Ok(Source::Https("https://example.com/a.png".to_owned()))
        );
        assert_eq!(
            source("HTTPS://Example.com/a.png", None),
            Ok(Source::Https("HTTPS://Example.com/a.png".to_owned()))
        );
        for refused in [
            "http://example.com/a.png",
            "javascript:alert(1)",
            "ftp://x/a.png",
            "https://",
            "",
        ] {
            assert!(source(refused, Some(&folder())).is_err(), "{refused}");
        }
    }

    /// A data URI of the four kinds is taken, whitespace out of its body;
    /// another kind, or what is not base64, is not.
    #[test]
    fn a_data_uri_of_a_known_kind_is_taken() {
        assert_eq!(
            source("data:image/PNG;base64,iVBO Rw0K\nGgo=", None),
            Ok(Source::Data {
                kind: "png",
                base64: "iVBORw0KGgo=".to_owned()
            })
        );
        assert!(matches!(
            source("data:image/webp;base64,UklG", None),
            Ok(Source::Data { kind: "webp", .. })
        ));
        for refused in [
            "data:image/svg+xml;base64,PHN2Zz4=",
            "data:text/html;base64,PGI+",
            "data:image/png,rawbytes",
            "data:image/png;base64,not*base64",
            "data:image/png;base64,",
        ] {
            assert!(source(refused, None).is_err(), "{refused}");
        }
    }

    /// A file named from the folder, or in a folder inside it, is taken;
    /// one with no folder set, or leading out of it, is not.
    #[test]
    fn a_file_is_taken_only_from_the_pictures_folder() {
        let folder = folder();
        assert_eq!(
            source("pumpkin.png", Some(&folder)),
            Ok(Source::File(folder.join("pumpkin.png")))
        );
        assert_eq!(
            source("ebon/pumpkin.png", Some(&folder)),
            Ok(Source::File(folder.join("ebon/pumpkin.png")))
        );
        let inside = folder.join("ebon").join("lantern.gif");
        assert_eq!(
            source(&inside.to_string_lossy(), Some(&folder)),
            Ok(Source::File(inside.clone())),
            "a whole path inside it"
        );
        assert!(source("pumpkin.png", None).is_err(), "no folder set");
        for refused in ["../secret.png", "ebon/../../secret.png"] {
            assert!(source(refused, Some(&folder)).is_err(), "{refused}");
        }
        let outside = if cfg!(windows) {
            r"C:\Windows\a.png"
        } else {
            "/etc/a.png"
        };
        assert!(source(outside, Some(&folder)).is_err(), "{outside}");
        assert!(
            source(&folder.to_string_lossy(), Some(&folder)).is_err(),
            "the folder itself is not a picture"
        );
    }

    /// A `file:` address is a path, and the folder's rule holds for it.
    #[test]
    fn a_file_address_is_a_path() {
        let folder = folder();
        let inside = folder.join("a.png");
        let address = format!("file:///{}", inside.to_string_lossy().replace('\\', "/"));
        let taken = source(&address, Some(&folder));
        assert!(matches!(taken, Ok(Source::File(_))), "{address}: {taken:?}");
        let outside = if cfg!(windows) {
            "file:///C:/Windows/a.png"
        } else {
            "file:///etc/a.png"
        };
        assert!(source(outside, Some(&folder)).is_err());
    }

    /// Each kind is told by how its file begins; anything else is none.
    #[test]
    fn a_kind_is_told_by_its_first_bytes() {
        assert_eq!(kind_of(b"\x89PNG\r\n\x1a\n...."), Some("png"));
        assert_eq!(kind_of(b"\xff\xd8\xff\xe0...."), Some("jpeg"));
        assert_eq!(kind_of(b"GIF89a...."), Some("gif"));
        assert_eq!(kind_of(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(kind_of(b"<svg xmlns=..."), None);
        assert_eq!(kind_of(b"RIFF\0\0\0\0WAVE"), None, "another RIFF");
        assert_eq!(kind_of(b""), None);
    }

    /// A file's real path decides: one in the folder is within it, one
    /// outside is not, nor is one not there.
    #[test]
    fn the_real_path_decides() {
        let root = std::env::temp_dir().join(format!("hydra-pictures-{}", std::process::id()));
        let folder = root.join("pictures");
        let _ = std::fs::create_dir_all(folder.join("ebon"));
        let inside = folder.join("ebon").join("a.png");
        let outside = root.join("b.png");
        std::fs::write(&inside, b"x").expect("written");
        std::fs::write(&outside, b"x").expect("written");
        assert!(within(&inside, &folder));
        assert!(!within(&outside, &folder));
        assert!(!within(&folder.join("none.png"), &folder), "not there");
        let _ = std::fs::remove_dir_all(&root);
    }
}
