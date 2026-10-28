//! The combat log's listener on a session over a stand-in game: it lets go
//! of the session as it ends.
use std::sync::Arc;
use std::time::Duration;

use hydra_ledger::{Ledger, Who};
use hydra_net::AnsweringSource;
use hydra_session::{Session, State};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// With the game hung up, the test's handle is the last one held: the
/// listener has let go, and the session's log, events and state go too.
#[tokio::test]
async fn the_listener_lets_go_of_a_session_that_ended() {
    let dir = std::env::temp_dir().join(format!("hydra-combat-listener-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    hydra_combat_log::start(
        &handle,
        &ledger,
        Who::new("prime", "Ashryn"),
        Arc::new(|_| {}),
    )
    .expect("the log started");
    tokio::spawn(session.run());
    let mut ready = false;
    for _ in 0..600 {
        if handle
            .snapshot()
            .await
            .is_some_and(|snapshot| snapshot.lifecycle == State::Ready)
        {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(ready, "the session came up");
    assert!(handle.holders() > 1, "the listener holds the session");
    game.hang_up();
    for _ in 0..600 {
        if handle.holders() == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still held by {} more", handle.holders() - 1);
}
