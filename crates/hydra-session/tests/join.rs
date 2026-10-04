//! A late joiner -- a walk set out from a typed command -- takes the state
//! and the stream together (`SessionHandle::join`), and writes its own lines
//! at once (`SessionHandle::write`).
//!
//! Blueprint: Cena's `SessionObserver::subscribe`. No test here reaches a
//! live service: the game is an `AnsweringSource`, and time is paused.

use std::time::Duration;

use hydra_net::AnsweringSource;
use hydra_session::{Event, Origin, Session};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

/// What the snapshot holds is not in the stream, and what follows it is:
/// neither missed nor seen twice.
#[tokio::test(start_paused = true)]
async fn the_stream_starts_just_after_the_state() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(b"<nav rm='1001'/>\n<prompt time=\"1\">&gt;</prompt>\n");
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;

    let (snapshot, mut events) = handle.join().await.expect("a running session");
    assert_eq!(snapshot.state.room.id.as_deref(), Some("1001"));
    assert!(events.try_recv().is_err(), "nothing old in the stream");

    game.say(b"<nav rm='1002'/>\n<prompt time=\"2\">&gt;</prompt>\n");
    tokio::time::sleep(Duration::from_millis(10)).await;
    let mut state = snapshot.state;
    while let Ok(event) = events.try_recv() {
        if let Event::Frame(frame) = event {
            state.apply(&frame);
        }
    }
    assert_eq!(state.room.id.as_deref(), Some("1002"));
    running.abort();
}

/// A walker's line is written at once, and told as the walker's.
#[tokio::test(start_paused = true)]
async fn a_walkers_line_is_written_and_said_to_be_travels() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let mut events = handle.subscribe();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;

    assert!(handle.write("north", Origin::Travel).await);
    assert_eq!(game.lines(), ["north"]);
    let sent = std::iter::from_fn(|| events.try_recv().ok()).find_map(|event| match event {
        Event::Sent { line, origin } => Some((line, origin)),
        _ => None,
    });
    assert_eq!(sent, Some(("north".to_owned(), Origin::Travel)));
    running.abort();
}
