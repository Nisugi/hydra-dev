//! The web page's layout for a wide screen -- where its modules sit, and how
//! big -- kept in the data folder beside the other layouts, so every device
//! and browser finds it as last left.
//!
//! **Shared, or a character's own.** Every character uses one shared layout,
//! `layouts/web.json`, unless it has its own, `layouts/<game>_<name>.web.json`
//! beside its windows' layout. A character can share its own (it becomes the
//! shared one, and its own is set aside), take a copy of the shared one as
//! its own, or go back to the shared one (its own set aside).
//!
//! The page asks as it would of an HTTP server: `GET` reads the layout the
//! character uses, `PUT` keeps a new one there, and `SHARE`, `OWN` and
//! `SHARED` make those changes. What is kept is the page's own: an envelope
//! of a storage version, a revision and the layout, read here only for its
//! revision. A `PUT` older than what is kept is refused with what is kept,
//! so two pages saving at once settle on the newer: each answer has the
//! files to itself from its read to its write, and a write replaces a file
//! whole.

use std::path::{Path, PathBuf};

/// The folder in the data folder the layouts are kept in.
pub const FOLDER: &str = "layouts";

/// The shared layout's file, in [`FOLDER`].
pub const SHARED: &str = "web.json";

/// The most a layout kept may be.
const MOST: usize = 64 * 1024;

/// The envelope version the page writes.
const STORAGE_VERSION: u64 = 1;

/// Where one character's layout may be kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    /// Its own.
    pub own: PathBuf,
    /// The one every character shares.
    pub shared: PathBuf,
    /// Where an earlier Hydra kept its own: moved to `own` when read.
    earlier: PathBuf,
}

/// Where `name` on `game` (the game's code `instance`) keeps its layout, in
/// `data`.
#[must_use]
pub fn files(data: &Path, (game, instance): (&str, Option<&str>), name: &str) -> Files {
    let plain = |text: &str| -> String {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
    };
    let folder = data.join(FOLDER);
    Files {
        own: hydra_board::kept::file(&folder, instance, name).with_extension("web.json"),
        shared: folder.join(SHARED),
        earlier: data.join("web").join(format!(
            "{}_{}.workspace.json",
            plain(game).to_uppercase(),
            plain(name).to_lowercase()
        )),
    }
}

/// An answer: its status, as HTTP's; the layout kept, when it is said; and
/// whether the character uses the shared one.
pub type Answer = (u16, Option<String>, bool);

/// Answer `method` on `files`, `body` what a `PUT` keeps. No other answer
/// for those files is given meanwhile, by any page.
pub async fn answer(files: &Files, method: &str, body: Option<&str>) -> Answer {
    let (files, method, body) = (files.clone(), method.to_owned(), body.map(str::to_owned));
    // The files are read and written as one change, on a thread that may
    // wait for them: the character's own first, then the shared one, always
    // in that order, so two answers never wait on each other.
    tokio::task::spawn_blocking(move || {
        hydra_session::store::changing(&files.own, || {
            hydra_session::store::changing(&files.shared, || {
                answered(&files, &method, body.as_deref())
            })
        })
    })
    .await
    .unwrap_or((500, None, false))
}

/// The file at `path`, read; none when there is none, an error when it could
/// not be read.
fn read(path: &Path) -> Result<Option<String>, ()> {
    match std::fs::read_to_string(path) {
        Ok(kept) => Ok(Some(kept)),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// `text` written whole to `path`.
fn write(path: &Path, text: &str) -> bool {
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    hydra_session::store::save_bytes(folder, path, text.as_bytes()).is_ok()
}

/// The character's own layout set aside, beside it, not lost.
fn set_aside(own: &Path) -> bool {
    std::fs::rename(own, own.with_extension("web.json.aside")).is_ok()
}

/// [`answer`], the files held.
fn answered(files: &Files, method: &str, body: Option<&str>) -> Answer {
    // An earlier Hydra's file becomes the character's own, once.
    if !files.own.exists() && files.earlier.exists() {
        if let Some(folder) = files.own.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::rename(&files.earlier, &files.own);
    }
    let (Ok(own), Ok(shared)) = (read(&files.own), read(&files.shared)) else {
        return (500, None, false);
    };
    let sharing = own.is_none();
    match method {
        "GET" => match own.or(shared) {
            Some(kept) => (200, Some(kept), sharing),
            None => (404, None, sharing),
        },
        "PUT" => {
            let (path, kept) = if sharing {
                (&files.shared, shared)
            } else {
                (&files.own, own)
            };
            let (status, body) = put(path, kept, body);
            (status, body, sharing)
        }
        "SHARE" => match own {
            Some(own) if write(&files.shared, &own) && set_aside(&files.own) => {
                (200, Some(own), true)
            }
            Some(_) => (500, None, false),
            None => (200, shared, true),
        },
        "OWN" => match (own, shared) {
            (Some(own), _) => (200, Some(own), false),
            (None, Some(shared)) if write(&files.own, &shared) => (200, Some(shared), false),
            (None, Some(_)) => (500, None, true),
            (None, None) => (404, None, true),
        },
        "SHARED" => match own {
            Some(_) if set_aside(&files.own) => match shared {
                Some(shared) => (200, Some(shared), true),
                None => (404, None, true),
            },
            Some(_) => (500, None, false),
            None => match shared {
                Some(shared) => (200, Some(shared), true),
                None => (404, None, true),
            },
        },
        _ => (400, None, sharing),
    }
}

/// `body` kept at `path` over `kept`, unless older: the status, and what is
/// kept when an older one is refused.
fn put(path: &Path, kept: Option<String>, body: Option<&str>) -> (u16, Option<String>) {
    let Some(body) = body else {
        return (400, None);
    };
    if body.len() > MOST {
        return (413, None);
    }
    let Some(revision) = revision(body) else {
        return (400, None);
    };
    if let Some(kept) = kept
        && revision_or_zero(&kept) > revision
    {
        return (412, Some(kept));
    }
    if write(path, body) {
        (200, None)
    } else {
        (500, None)
    }
}

/// The revision of `text`, a layout's envelope; `None` when it is not one.
fn revision(text: &str) -> Option<u64> {
    let envelope: serde_json::Value = serde_json::from_str(text).ok()?;
    if envelope["storage_version"].as_u64() != Some(STORAGE_VERSION)
        || !envelope["layout"].is_object()
    {
        return None;
    }
    envelope["revision"].as_u64()
}

/// The revision of what is kept; one that does not read is overwritten.
fn revision_or_zero(text: &str) -> u64 {
    revision(text).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(revision: u64) -> String {
        format!(r#"{{"storage_version":1,"revision":{revision},"layout":{{"version":1}}}}"#)
    }

    /// A data folder of a test's own.
    fn data(name: &str) -> PathBuf {
        let data =
            std::env::temp_dir().join(format!("hydra-web-layout-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        data
    }

    /// Nothing kept, then kept and read; an older one refused with the
    /// newer; a layout that is not one refused. A character with none of
    /// its own keeps the shared one.
    #[tokio::test]
    async fn a_layout_is_kept_and_the_newer_wins() {
        let data = data("kept");
        let files = files(&data, ("GS3", Some("GS3")), "Tester");
        assert!(
            files.own.ends_with("layouts/gs3_tester.web.json"),
            "{}",
            files.own.display()
        );
        assert!(files.shared.ends_with("layouts/web.json"));
        assert_eq!(answer(&files, "GET", None).await, (404, None, true));
        assert_eq!(
            answer(&files, "PUT", Some(&envelope(5))).await,
            (200, None, true)
        );
        assert_eq!(
            answer(&files, "GET", None).await,
            (200, Some(envelope(5)), true)
        );
        assert!(files.shared.exists() && !files.own.exists());
        assert_eq!(
            answer(&files, "PUT", Some(&envelope(4))).await,
            (412, Some(envelope(5)), true)
        );
        assert_eq!(answer(&files, "PUT", Some("{}")).await, (400, None, true));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A character takes its own copy and changes it alone; shares it, and
    /// every character has it; goes back to the shared one.
    #[tokio::test]
    async fn a_layout_is_shared_owned_and_given_back() {
        let data = data("shared");
        let mine = files(&data, ("GS3", Some("GS3")), "Mine");
        let other = files(&data, ("GS3", Some("GS3")), "Other");
        let _ = answer(&mine, "PUT", Some(&envelope(1))).await;
        assert_eq!(
            answer(&mine, "OWN", None).await,
            (200, Some(envelope(1)), false)
        );
        assert_eq!(
            answer(&mine, "PUT", Some(&envelope(2))).await,
            (200, None, false)
        );
        assert_eq!(
            answer(&other, "GET", None).await,
            (200, Some(envelope(1)), true)
        );
        assert_eq!(
            answer(&mine, "SHARE", None).await,
            (200, Some(envelope(2)), true)
        );
        assert_eq!(
            answer(&other, "GET", None).await,
            (200, Some(envelope(2)), true)
        );
        assert!(!mine.own.exists() && mine.own.with_extension("web.json.aside").exists());
        let _ = answer(&mine, "OWN", None).await;
        assert_eq!(
            answer(&mine, "SHARED", None).await,
            (200, Some(envelope(2)), true)
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// An earlier Hydra's file is the character's own.
    #[tokio::test]
    async fn an_earlier_file_is_moved_beside_the_layouts() {
        let data = data("earlier");
        let files = files(&data, ("GS3", Some("GS3")), "Tester");
        let earlier = data.join("web").join("GS3_tester.workspace.json");
        std::fs::create_dir_all(earlier.parent().unwrap()).unwrap();
        std::fs::write(&earlier, envelope(3)).unwrap();
        assert_eq!(
            answer(&files, "GET", None).await,
            (200, Some(envelope(3)), false)
        );
        assert!(files.own.exists() && !earlier.exists());
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Pages saving at once settle on the newest, whatever order their
    /// saves land in.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn saves_at_once_settle_on_the_newest() {
        let data = data("race");
        let files = files(&data, ("GS3", Some("GS3")), "Tester");
        let saves: Vec<_> = (1..=40)
            .map(|revision| {
                let files = files.clone();
                tokio::spawn(async move { answer(&files, "PUT", Some(&envelope(revision))).await })
            })
            .collect();
        for save in saves {
            let (status, _, _) = save.await.expect("answered");
            assert!(status == 200 || status == 412, "{status}");
        }
        assert_eq!(
            answer(&files, "GET", None).await,
            (200, Some(envelope(40)), true)
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A name cannot lead the file out of its folder.
    #[test]
    fn a_name_is_only_its_letters() {
        let files = files(Path::new("data"), ("GS3", Some("GS3")), "../../x");
        assert!(files.own.starts_with(Path::new("data").join("layouts")));
        assert_eq!(
            files.earlier,
            Path::new("data").join("web").join("GS3_x.workspace.json")
        );
    }
}
