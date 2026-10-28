//! The recorder on a session over a stand-in game: bars said become pulses
//! in a ledger of the test's own.
#![expect(
    clippy::expect_used,
    reason = "a test's own setup failing fails the test, as a test does"
)]

use std::time::Duration;

use hydra_ledger::{Ledger, Pulse, SnapshotKind, Source, Who};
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
    Who::new("prime", "Ashryn")
}

/// A running session over the answering game, the recorder on it over a
/// fresh ledger.
fn session(name: &str) -> (SessionHandle, TranscriptHandle, Ledger, Scratch) {
    let dir = std::env::temp_dir().join(format!("hydra-exp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let writer = ledger.writer().expect("a writer");
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    hydra_exp::start(&handle, &ledger, writer, &who());
    tokio::spawn(session.run());
    (handle, game, ledger, Scratch(dir))
}

fn bar(exp: u64) -> Vec<u8> {
    format!(
        "<dialogData id='expr'><progressBar id='mindState' value='90' text='clear' \
         field_exp='500' max_field_exp='1403' ascension_exp='10' exp='{exp}' until_next='999'/>\
         </dialogData>\n<prompt time=\"101\">&gt;</prompt>\n"
    )
    .into_bytes()
}

/// Until `done` holds, or a while.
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

fn pulses(ledger: &Ledger) -> Vec<Pulse> {
    ledger
        .reader()
        .expect("a reader")
        .pulses(&who(), 0, i64::MAX)
        .expect("read")
}

#[tokio::test]
async fn bars_said_become_pulses_and_a_report_a_snapshot() {
    let (handle, game, ledger, _scratch) = session("bars");
    // Ready: the recorder has joined, and hears what is said next rather
    // than finding it in its baseline.
    assert!(state_until(&handle, |s| s.lifecycle == State::Ready).await);
    game.say(&bar(1000));
    assert!(
        state_until(&handle, |s| s.state.character.experience.experience
            == Some(1000))
        .await
    );
    game.say(&bar(1063));
    assert!(
        until(|| pulses(&ledger).len() == 1).await,
        "the first pulse"
    );
    // The clerk's word, then the reward: the guild's count is read at the
    // look, so the word must be in the state before the bar is heard.
    game.say(b"A clerk says, \"All done with that assignment?  Good job!\"\n<prompt time=\"102\">&gt;</prompt>\n");
    assert!(state_until(&handle, |s| s.state.bounty.finished == 1).await);
    game.say(&bar(2063));
    assert!(until(|| pulses(&ledger).len() == 2).await, "the reward");
    game.say(b"Voln Favor: 4,321\n<prompt time=\"103\">&gt;</prompt>\n");
    game.say(&bar(2100));
    assert!(
        until(|| pulses(&ledger).len() == 3).await,
        "the third pulse"
    );

    let rows = pulses(&ledger);
    assert_eq!(
        rows.iter()
            .map(|p| (p.exp_gained, p.source))
            .collect::<Vec<_>>(),
        [
            (63, Source::Normal),
            (1000, Source::Bounty),
            (37, Source::Normal)
        ]
    );
    assert_eq!(rows[0].until_next, Some(999));
    let favor = ledger
        .reader()
        .expect("a reader")
        .snapshots(&who(), SnapshotKind::Favor, 0, i64::MAX)
        .expect("read");
    assert_eq!(favor.len(), 1);
    assert_eq!(favor[0].value, Some(4321));
}

/// Every report the catalogue names is one the parser knows; a line run
/// reads, and a word that writes is refused by it.
#[test]
fn every_catalogued_report_parses_and_a_run_never_writes() {
    use hydra_exp::{CATALOG, Takes};
    for entry in CATALOG {
        let argument = match entry.takes {
            Takes::Nothing => "",
            Takes::Span => "13:05 15:02",
        };
        let line = entry.command(argument);
        let rest = line.trim_start_matches("exp").trim();
        assert!(
            hydra_exp::parse(rest, 1_700_000_000).is_ok(),
            "{}: `{line}` does not parse",
            entry.name
        );
        assert!(entry.matches(entry.name));
    }
    let dir = std::env::temp_dir().join(format!("hydra-exp-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ledger = hydra_ledger::Ledger::open(hydra_ledger::Ledger::path_in(&dir)).unwrap();
    let who = hydra_ledger::Who::new("prime", "Nisugi");
    assert!(hydra_exp::run(&ledger, &who, "exp today", 1_700_000_000).is_ok());
    let refused = hydra_exp::run(&ledger, &who, "exp clean", 1_700_000_000).unwrap_err();
    assert!(refused.contains("never clicked"), "{refused}");
    let _ = std::fs::remove_dir_all(&dir);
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
