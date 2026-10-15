//! Each character's workspace on the web page -- where its modules sit, and
//! how big -- kept in the data folder, so every device and browser that
//! shows the character finds it as last left.
//!
//! The page asks as it would of an HTTP server: `GET` reads what is kept,
//! `PUT` keeps a new one. What is kept is the page's own: an envelope of a
//! storage version, a revision and the layout, read here only for its
//! revision. A `PUT` older than what is kept is refused with what is kept,
//! so two pages saving at once settle on the newer: each answer has the
//! file to itself from its read to its write, and a write replaces the file
//! whole.

use std::path::{Path, PathBuf};

/// The folder in the data folder the workspaces are kept in.
pub const FOLDER: &str = "web";

/// The most a workspace kept may be.
const MOST: usize = 64 * 1024;

/// The envelope version the page writes.
const STORAGE_VERSION: u64 = 1;

/// The file `name` on `game` keeps its workspace in, in `data`.
#[must_use]
pub fn path(data: &Path, game: &str, name: &str) -> PathBuf {
    let plain = |text: &str| -> String {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
    };
    data.join(FOLDER).join(format!(
        "{}_{}.workspace.json",
        plain(game).to_uppercase(),
        plain(name).to_lowercase()
    ))
}

/// Answer `method` on the workspace kept at `path`, `body` what a `PUT`
/// keeps: the status, as HTTP's, and what is kept when it is said. No other
/// answer for that file is given meanwhile, by any page.
pub async fn answer(path: &Path, method: &str, body: Option<&str>) -> (u16, Option<String>) {
    let (path, method, body) = (path.to_owned(), method.to_owned(), body.map(str::to_owned));
    // The file is read and written as one change, on a thread that may
    // wait for it.
    tokio::task::spawn_blocking(move || {
        hydra_session::store::changing(&path, || answered(&path, &method, body.as_deref()))
    })
    .await
    .unwrap_or((500, None))
}

/// [`answer`], the file held.
fn answered(path: &Path, method: &str, body: Option<&str>) -> (u16, Option<String>) {
    let kept = match std::fs::read_to_string(path) {
        Ok(kept) => Some(kept),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return (500, None),
    };
    match method {
        "GET" => match kept {
            Some(kept) => (200, Some(kept)),
            None => (404, None),
        },
        "PUT" => {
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
            let folder = path.parent().unwrap_or_else(|| Path::new("."));
            match hydra_session::store::save_bytes(folder, path, body.as_bytes()) {
                Ok(()) => (200, None),
                Err(_) => (500, None),
            }
        }
        _ => (400, None),
    }
}

/// The revision of `text`, a workspace envelope; `None` when it is not one.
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

    /// Nothing kept, then kept and read; an older one refused with the
    /// newer; a workspace that is not one refused.
    #[tokio::test]
    async fn a_workspace_is_kept_and_the_newer_wins() {
        let data = std::env::temp_dir().join(format!("hydra-web-workspace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let path = path(&data, "GS3", "Tester");
        assert!(
            path.ends_with("web/GS3_tester.workspace.json"),
            "{}",
            path.display()
        );
        assert_eq!(answer(&path, "GET", None).await, (404, None));
        assert_eq!(answer(&path, "PUT", Some(&envelope(5))).await, (200, None));
        assert_eq!(answer(&path, "GET", None).await, (200, Some(envelope(5))));
        assert_eq!(
            answer(&path, "PUT", Some(&envelope(4))).await,
            (412, Some(envelope(5)))
        );
        assert_eq!(answer(&path, "PUT", Some(&envelope(6))).await, (200, None));
        assert_eq!(answer(&path, "PUT", Some("{}")).await, (400, None));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Pages saving at once settle on the newest, whatever order their
    /// saves land in: each answer reads, checks and writes the file before
    /// another may.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn saves_at_once_settle_on_the_newest() {
        let data =
            std::env::temp_dir().join(format!("hydra-web-workspace-race-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let path = path(&data, "GS3", "Tester");
        let saves: Vec<_> = (1..=40)
            .map(|revision| {
                let path = path.clone();
                tokio::spawn(async move { answer(&path, "PUT", Some(&envelope(revision))).await })
            })
            .collect();
        for save in saves {
            let (status, _) = save.await.expect("answered");
            assert!(status == 200 || status == 412, "{status}");
        }
        assert_eq!(answer(&path, "GET", None).await, (200, Some(envelope(40))));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A name cannot lead the file out of its folder.
    #[test]
    fn a_name_is_only_its_letters() {
        let path = path(Path::new("data"), "GS3", "../../x");
        assert_eq!(
            path,
            Path::new("data").join("web").join("GS3_x.workspace.json")
        );
    }
}
