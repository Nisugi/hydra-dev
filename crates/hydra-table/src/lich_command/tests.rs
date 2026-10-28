//! `.lich`'s tests: the switch, the view and Lich's folder, each kept.

use std::path::{Path, PathBuf};
use std::time::Duration;

use hydra_net::AnsweringSource;
use hydra_session::{Session, SessionHandle};

use hydra_session::lich::View;

use super::{Lichs, Seat, folder, keep_folder, keep_switch, switch};

const DEADLINE: Duration = Duration::from_secs(90);

/// A data folder of its own, with a Lich in it: the relay's stand-in, as
/// `lich.rbw`.
fn data_with_lich(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-lich-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let lich = dir.join("Lich5");
    std::fs::create_dir_all(&lich).unwrap();
    let standin =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../hydra-lich/tests/fixtures/standin_lich.rb");
    std::fs::copy(standin, lich.join("lich.rbw")).unwrap();
    keep_folder(&dir, &lich.display().to_string()).unwrap();
    dir
}

/// Whether this machine has a Ruby to run the stand-in with; said on the
/// test's output when it has none, and the test then checks nothing.
fn has_ruby() -> bool {
    let found = hydra_lich::find_ruby().is_some();
    if !found {
        eprintln!("skipped: no Ruby on this machine to run the stand-in Lich");
    }
    found
}

/// Whether `handle`'s Lich runs, once it has settled to `running`.
async fn settles(handle: &SessionHandle, running: bool) -> bool {
    tokio::time::timeout(DEADLINE, async {
        while handle.lich_running() != running {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .is_ok()
}

/// `.lich on` starts the character's Lich and keeps it on; `.lich off`
/// stops it and keeps it off; a character kept on starts its Lich when it
/// starts again.
#[tokio::test(flavor = "multi_thread")]
async fn lich_on_and_off_are_kept_for_the_character() {
    if !has_ruby() {
        return;
    }
    let dir = data_with_lich("switch");
    let (source, _game) = AnsweringSource::logged_in(b"<prompt time=\"1\">&gt;</prompt>\n");
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    let seat = Seat {
        character: "GS3:Tester".to_owned(),
        dir: dir.clone(),
    };
    let lichs = Lichs::default();
    lichs.kept_on(&handle, &seat);
    assert!(!handle.lich_running(), "off until asked");
    assert!(!switch(&seat).unwrap().on);

    lichs.answer(&handle, &seat, &["on"], "");
    assert!(settles(&handle, true).await, "started");
    assert!(switch(&seat).unwrap().on, "kept on");
    lichs.answer(&handle, &seat, &["off"], "");
    assert!(settles(&handle, false).await, "stopped");
    assert!(!switch(&seat).unwrap().on, "kept off");

    keep_switch(&seat, |switch| switch.on = true).unwrap();
    lichs.kept_on(&handle, &seat);
    assert!(settles(&handle, true).await, "started with the character");
    lichs.shutdown().await;
    assert!(!handle.lich_running());
    running.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Kept on, a character's Lich starts once the game has let it in, and
/// not while it is still logging in.
#[tokio::test(flavor = "multi_thread")]
async fn a_lich_kept_on_starts_once_the_character_is_in() {
    if !has_ruby() {
        return;
    }
    let dir = data_with_lich("ready");
    let seat = Seat {
        character: "GS3:Tester".to_owned(),
        dir: dir.clone(),
    };
    keep_switch(&seat, |switch| switch.on = true).unwrap();
    let lichs = Lichs::default();

    // A source that only answers never lets the character in.
    let (source, _game) = AnsweringSource::new(b"<prompt time=\"1\">&gt;</prompt>\n");
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    lichs.once_ready_at(&handle, seat.clone());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!handle.lich_running(), "still logging in");
    assert!(lichs.lock().is_empty(), "not started");
    running.abort();

    let (source, _game) = AnsweringSource::logged_in(b"<prompt time=\"1\">&gt;</prompt>\n");
    let session = Session::new(source);
    let handle = session.handle();
    lichs.once_ready_at(&handle, seat);
    let running = tokio::spawn(session.run());
    assert!(settles(&handle, true).await, "started once in");
    lichs.shutdown().await;
    running.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The view is kept beside the switch, changing neither, and told to the
/// window at once and as the character starts.
#[tokio::test]
async fn the_view_is_kept_and_told() {
    let dir = std::env::temp_dir().join(format!("hydra-lich-view-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let session = Session::new(hydra_net::ReplaySource::from_bytes(b""));
    let handle = session.handle();
    let mut events = handle.subscribe();
    let seat = Seat {
        character: "GS3:Tester".to_owned(),
        dir: dir.clone(),
    };
    keep_switch(&seat, |switch| switch.on = false).unwrap();
    let lichs = Lichs::default();
    lichs.answer(&handle, &seat, &["view", "game"], "");
    let kept = switch(&seat).unwrap();
    assert_eq!((kept.on, kept.view), (false, Some(View::Game)));
    lichs.kept_on(&handle, &seat);
    let views: Vec<View> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            hydra_session::Event::LichView(view) => Some(view),
            _ => None,
        })
        .collect();
    assert_eq!(views, [View::Game, View::Game], "at once, and at the start");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where Lich is is kept once it holds `lich.rbw`, and read back.
#[test]
fn the_folder_is_kept_once_it_holds_lich() {
    let dir = std::env::temp_dir().join(format!("hydra-lich-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let lich = dir.join("Lich5");
    std::fs::create_dir_all(&lich).unwrap();
    assert_eq!(folder(&dir), Ok(None));
    assert!(keep_folder(&dir, &lich.display().to_string()).is_err());
    std::fs::write(lich.join("lich.rbw"), "").unwrap();
    assert!(keep_folder(&dir, &format!("\"{}\"", lich.display())).is_ok());
    assert_eq!(folder(&dir), Ok(Some(lich)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder said relative to where Hydra was started is kept whole: Lich
/// runs in its own folder, where the relative path would be looked for
/// again from there.
#[test]
fn a_relative_folder_is_kept_whole() {
    let dir = std::env::temp_dir().join(format!("hydra-lich-relative-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let relative = PathBuf::from(format!(
        "../../target/hydra-lich-rel-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&relative).unwrap();
    std::fs::write(relative.join("lich.rbw"), "").unwrap();
    let kept = keep_folder(&dir, &relative.display().to_string());
    let saved = folder(&dir);
    let _ = std::fs::remove_dir_all(&relative);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(kept.is_ok(), "{kept:?}");
    let saved = saved.unwrap().unwrap();
    assert!(saved.is_absolute(), "{}", saved.display());
}
