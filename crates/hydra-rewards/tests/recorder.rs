//! The recorder on a session over a stand-in game: the two lines the game
//! says at login become one row, and the same day's lines again add none.
#![expect(
    clippy::expect_used,
    reason = "a test's own setup failing fails the test, as a test does"
)]

use std::time::Duration;

use hydra_ledger::{Ledger, Reward, Who};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::{Session, SessionHandle, State};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn who() -> Who {
    Who::new("prime", "Nerten")
}

fn session(name: &str) -> (SessionHandle, TranscriptHandle, Ledger, Scratch) {
    let dir = std::env::temp_dir().join(format!("hydra-rewards-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let writer = ledger.writer().expect("a writer");
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    hydra_rewards::start(&handle, writer, &who());
    tokio::spawn(session.run());
    (handle, game, ledger, Scratch(dir))
}

async fn until(mut done: impl FnMut() -> bool) -> bool {
    for _ in 0..600 {
        if done() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// Until the session's state satisfies `done`, or a while.
async fn state_until(
    handle: &SessionHandle,
    mut done: impl FnMut(&hydra_session::Snapshot) -> bool,
) -> bool {
    for _ in 0..600 {
        if let Some(snapshot) = handle.snapshot().await
            && done(&snapshot)
        {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

fn rewards(ledger: &Ledger) -> Vec<Reward> {
    ledger
        .reader()
        .expect("a reader")
        .rewards(&who(), 10)
        .expect("read")
}

const LOGIN: &[u8] = b"Thank you for logging into GemStone IV for 2 consecutive days!\n\
You have earned the following reward: 1 Random Magical Crystal!  You may use the <d cmd='BOOST'>BOOST</d> command to access this reward!\n\
<prompt time=\"101\">&gt;</prompt>\n";

#[tokio::test]
async fn the_login_lines_become_one_row_a_day() {
    let (handle, game, ledger, _scratch) = session("login");
    let mut ready = false;
    for _ in 0..600 {
        if let Some(snapshot) = handle.snapshot().await
            && snapshot.lifecycle == State::Ready
        {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(ready);
    game.say(LOGIN);
    assert!(until(|| rewards(&ledger).len() == 1).await, "the reward");
    let row = &rewards(&ledger)[0];
    assert_eq!(row.reward, "1 Random Magical Crystal");
    assert_eq!(row.streak, Some(2));
    assert_eq!(
        row.thanks,
        "Thank you for logging into GemStone IV for 2 consecutive days!"
    );
    assert!(
        row.line
            .starts_with("You have earned the following reward:")
    );
    // The same day's lines again are the same reward: no second row.
    game.say(LOGIN);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(rewards(&ledger).len(), 1);
}

/// The recorder lets go of the session as it ends: with the game hung up,
/// the test's handle is the last one held, so the session's log, events
/// and state go with it.
#[tokio::test]
async fn the_recorder_lets_go_of_a_session_that_ended() {
    let (handle, game, _ledger, _scratch) = session("ended");
    assert!(state_until(&handle, |s| s.lifecycle == State::Ready).await);
    assert!(handle.holders() > 1, "the recorder holds the session");
    game.hang_up();
    assert!(
        until(|| handle.holders() == 1).await,
        "still held by {} more",
        handle.holders() - 1
    );
}
