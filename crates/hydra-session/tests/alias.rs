//! Aliases on a session: what is typed expands through the character's
//! aliases before it is sent, each command an alias makes sent as typed and
//! never expanded again; a wait holds only the alias; stopping the queue
//! stops an alias still waiting.
//!
//! The connection is an `AnsweringSource`, and time is paused.
#![expect(
    clippy::panic,
    reason = "a test's own setup failing fails the test, as a test does"
)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use hydra_net::AnsweringSource;
use hydra_session::alias::{self, Aliases, Whose};
use hydra_session::{Event, Session, SessionHandle};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";
const ME: &str = "Prime_Ashryn";

/// A data folder of its own for `name`, holding `aliases` as everyone's.
fn data(name: &str, aliases: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-alias-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (trigger, target) in aliases {
        alias::change(&dir, |file| file.put(Whose::Everyone, trigger, target))
            .unwrap_or_else(|why| panic!("{why}"));
    }
    dir
}

/// A running session over the answering game, its aliases from `dir`.
fn session(dir: &Path) -> (SessionHandle, hydra_net::TranscriptHandle) {
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    assert!(handle.set_aliases(Aliases::new(dir.to_owned(), ME.to_owned())));
    tokio::spawn(session.run());
    (handle, game)
}

#[tokio::test(start_paused = true)]
async fn a_typed_alias_sends_its_commands_with_the_rest_in_place() {
    let dir = data("rest", &[("zap", "prep 901\\rcast \\?"), ("ls", "look")]);
    let (handle, game) = session(&dir);
    handle.send_typed("zap kobold").await;
    handle.send_typed("ls in bag").await;
    handle.send_typed("north").await;
    assert_eq!(
        game.lines(),
        ["prep 901", "cast kobold", "look in bag", "north"]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// What an alias makes is not expanded again: an alias of itself, or of
/// another alias, sends its target as written.
#[tokio::test(start_paused = true)]
async fn what_an_alias_makes_is_never_expanded_again() {
    let dir = data("again", &[("a", "b"), ("b", "look"), ("ls", "ls")]);
    let (handle, game) = session(&dir);
    handle.send_typed("a").await;
    handle.send_typed("ls").await;
    assert_eq!(game.lines(), ["b", "ls"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A wait holds the alias alone: what is typed meanwhile goes at once, and
/// the rest of the alias when its wait is over.
#[tokio::test(start_paused = true)]
async fn a_wait_holds_only_its_alias() {
    let dir = data("wait", &[("hit", "prep 901\\rs2\\rattack")]);
    let (handle, game) = session(&dir);
    handle.send_typed("hit").await;
    assert_eq!(game.lines(), ["prep 901"]);
    handle.send_typed("look").await;
    assert_eq!(game.lines(), ["prep 901", "look"], "not held");
    tokio::time::sleep(Duration::from_millis(2100)).await;
    assert_eq!(game.lines(), ["prep 901", "look", "attack"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Stopping the queue stops an alias still waiting: the rest is never sent.
#[tokio::test(start_paused = true)]
async fn stopping_the_queue_stops_a_waiting_alias() {
    let dir = data("stop", &[("hit", "prep 901\\rs2\\rattack")]);
    let (handle, game) = session(&dir);
    handle.send_typed("hit").await;
    handle.clear_queue().await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(game.lines(), ["prep 901"]);
    // The next alias waits and sends as ever.
    handle.send_typed("hit").await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(game.lines(), ["prep 901", "prep 901", "attack"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file that does not read leaves what is typed as it is, and says why;
/// a target with nowhere for the rest says so.
#[tokio::test(start_paused = true)]
async fn a_broken_file_and_a_dropped_rest_are_said() {
    let dir = data("said", &[("both", "look\\rinv")]);
    let (handle, game) = session(&dir);
    let mut events = handle.subscribe();
    handle.send_typed("both now").await;
    assert_eq!(game.lines(), ["look", "inv"]);
    std::fs::write(dir.join(alias::FILE), "{ nonsense").unwrap_or_else(|why| panic!("{why}"));
    handle.send_typed("both").await;
    assert_eq!(game.lines(), ["look", "inv", "both"], "sent as typed");
    let mut said = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Notice(notice) = event {
            said.extend(notice.lines().iter().cloned());
        }
    }
    assert!(
        said.iter().any(|line| line.contains("no \\? for `now`")),
        "{said:?}"
    );
    assert!(
        said.iter().any(|line| line.starts_with("No aliases while")),
        "{said:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An `rt` straight after a command waits for the game to answer it: the
/// roundtime the answer states is waited out, and the rest goes when it
/// ends, never before the answer has come.
#[tokio::test(start_paused = true)]
async fn rt_after_a_command_waits_for_its_answer() {
    let dir = data("rt", &[("v", "weapon volley\rrt\rraise longbow")]);
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    assert!(handle.set_aliases(Aliases::new(dir.clone(), ME.to_owned())));
    tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;
    game.hold_replies();
    game.answer(
        "weapon volley",
        b"Roundtime: 3 sec.\n<roundTime value='103'/><prompt time=\"100\">R&gt;</prompt>\n",
    );
    handle.send_typed("v").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(game.lines(), ["weapon volley"], "not before the answer");
    game.release_one();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(game.lines(), ["weapon volley"], "not in its roundtime");
    game.release_replies();
    game.say(b"<prompt time=\"104\">&gt;</prompt>\n");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(game.lines(), ["weapon volley", "raise longbow"]);
    let _ = std::fs::remove_dir_all(&dir);
}
