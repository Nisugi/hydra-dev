//! One connection: the round trip, events, the game state, the quit, and a
//! replay twice over.
//!
//! No test here reaches a live service. A session's connection is an
//! `AnsweringSource` (a stand-in for the game that answers what is written to
//! it) or a `ReplaySource` over a real capture, and time is paused.

use std::time::Duration;

use hydra_net::{AnsweringSource, ReplaySource};
use hydra_protocol::Frame;
use hydra_session::{EndReason, Event, Farewell, Origin, Outcome, Session, State};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";
const WAIT: Duration = Duration::from_secs(5);

#[tokio::test(start_paused = true)]
async fn a_command_is_written_and_its_round_trip_ends_at_the_prompt() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.answer(
        "look",
        b"Obvious exits: none\n<prompt time=\"101\">&gt;</prompt>\n",
    );
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let outcome = handle.send("look", Origin::Player, WAIT).await;
    assert!(
        matches!(&outcome, Outcome::Confirmed(frame) if matches!(**frame, Frame::Text(_))),
        "{outcome:?}"
    );
    assert_eq!(game.lines(), ["look"]);

    let snapshot = handle.snapshot().await;
    assert_eq!(snapshot.and_then(|s| s.state.prompt), Some(">".to_owned()));
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn only_a_prompt_back_is_a_timeout_not_a_failure() {
    let (source, _game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    assert_eq!(
        handle.send("stance", Origin::Player, WAIT).await,
        Outcome::Timeout
    );
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn a_caller_that_stops_waiting_does_not_hold_up_the_next_command() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.hold_replies();
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    assert_eq!(
        handle
            .send("first", Origin::Player, Duration::from_secs(1))
            .await,
        Outcome::Timeout
    );
    game.release_replies();
    let second = handle.send("second", Origin::Player, WAIT).await;
    assert_eq!(game.lines(), ["first", "second"]);
    assert_ne!(second, Outcome::Dead);
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn events_come_in_wire_order_with_the_sent_line() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.answer(
        "look",
        b"You see nothing.\n<prompt time=\"101\">&gt;</prompt>\n",
    );
    let session = Session::new(source);
    let handle = session.handle();
    let mut events = handle.subscribe();
    let running = tokio::spawn(session.run());

    let _ = handle.send("look", Origin::Player, WAIT).await;
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        seen.push(event);
    }
    let sent = seen
        .iter()
        .position(|e| matches!(e, Event::Sent { line, origin: Origin::Player } if line == "look"));
    let prompt = seen
        .iter()
        .position(|e| matches!(e, Event::Prompt(text) if text == ">"));
    assert!(
        sent.is_some() && prompt.is_some() && sent < prompt,
        "{seen:?}"
    );
    assert!(seen.contains(&Event::StateChanged(State::Syncing)));
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn the_login_burst_makes_the_session_ready() {
    let (source, _game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let mut events = handle.subscribe();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let snapshot = handle.snapshot().await;
    assert_eq!(snapshot.map(|s| s.lifecycle), Some(State::Ready));
    let mut ready = false;
    while let Ok(event) = events.try_recv() {
        ready |= event == Event::StateChanged(State::Ready);
    }
    assert!(ready);
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn quit_waits_for_the_game_to_close() {
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let quitting = tokio::spawn({
        let handle = handle.clone();
        async move { handle.quit(Duration::from_secs(10)).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(game.lines(), ["quit"]);
    game.hang_up();
    assert_eq!(quitting.await.ok(), Some(Farewell::Acknowledged));
    let end = running.await.ok();
    assert_eq!(end.map(|e| e.reason), Some(EndReason::Cancelled));
    assert!(game.is_shutdown(), "the connection is closed, not leaked");
}

#[tokio::test(start_paused = true)]
async fn quit_typed_as_a_command_is_a_quit() {
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let typed = handle.send("QUIT", Origin::Player, WAIT).await;
    assert_eq!(typed, Outcome::Disconnected);
    game.hang_up();
    let end = running.await.ok();
    assert_eq!(
        end.map(|e| e.reason),
        Some(EndReason::Cancelled),
        "the game closing after a quit is not a lost connection"
    );
}

#[tokio::test(start_paused = true)]
async fn a_lost_connection_ends_an_unsupervised_session_and_its_waiters_hear() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.hold_replies();
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let waiting = tokio::spawn({
        let handle = handle.clone();
        async move { handle.send("look", Origin::Player, WAIT).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    game.hang_up();
    assert_eq!(waiting.await.ok(), Some(Outcome::Dead));
    let end = running.await.ok();
    assert_eq!(end.map(|e| e.reason), Some(EndReason::PeerClosed));
    assert_eq!(handle.snapshot().await.map(|s| s.lifecycle), None);
}

/// Criterion 7: the same recording, replayed twice, gives the same state.
#[tokio::test(start_paused = true)]
async fn a_replay_is_deterministic() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures/m2_model.xml");
    let bytes = std::fs::read(path).expect("the file is read");
    assert!(!bytes.is_empty(), "the fixture");

    let mut states = Vec::new();
    for _ in 0..2 {
        let end = Box::pin(Session::new(ReplaySource::from_bytes(&bytes)).run()).await;
        assert_eq!(end.reason, EndReason::PeerClosed, "a recording ends");
        states.push(end.state);
    }
    assert_eq!(states[0], states[1]);
    assert_eq!(states[0].room.id.as_deref(), Some("7503251"));
}

/// What a person types is written at once, in order, without waiting for
/// the last line's answer: a key held on `look` sends each press as it
/// comes. Hydra's own lines still wait their turn.
#[tokio::test(start_paused = true)]
async fn a_typed_line_is_written_at_once_not_queued() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.hold_replies();
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    for _ in 0..3 {
        assert_eq!(handle.send_typed("look").await, Outcome::Sent);
    }
    assert_eq!(
        game.lines(),
        ["look", "look", "look"],
        "no answer waited for"
    );
    let queued = {
        let handle = handle.clone();
        tokio::spawn(async move { handle.send("exp", Origin::Player, WAIT).await })
    };
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(game.lines(), ["look", "look", "look", "exp"]);
    let second = {
        let handle = handle.clone();
        tokio::spawn(async move { handle.send("info", Origin::Player, WAIT).await })
    };
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(game.lines().len(), 4, "Hydra's own line waits its turn");
    game.release_replies();
    let _ = (queued.await, second.await);
    assert_eq!(game.lines().last().map(String::as_str), Some("info"));
    running.abort();
}

/// A command whose caller stopped waiting still owns what the game sends
/// for it, up to its own prompt: its late answer never confirms the command
/// written after it.
#[tokio::test(start_paused = true)]
async fn a_late_answer_does_not_confirm_the_next_command() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.answer(
        "first",
        b"The first answer.\n<prompt time=\"101\">&gt;</prompt>\n",
    );
    game.hold_replies();
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    assert_eq!(
        handle
            .send("first", Origin::Player, Duration::from_secs(1))
            .await,
        Outcome::Timeout
    );
    let sending = handle.clone();
    let second = tokio::spawn(async move { sending.send("second", Origin::Player, WAIT).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(game.lines(), ["first", "second"]);
    // The game answers both now: the first's text and prompt, then the
    // second's prompt alone.
    game.release_replies();
    assert_eq!(second.await.ok(), Some(Outcome::Timeout));
    running.abort();
}

/// A command's deadline covers its wait to be taken in as well as its
/// answer: with the session's inbox full, a short deadline still ends on
/// time.
#[tokio::test(start_paused = true)]
async fn a_deadline_covers_the_wait_to_be_taken_in() {
    let (source, _game) = AnsweringSource::new(PROMPT);
    // Never run: nothing takes commands in, so the inbox fills.
    let session = Session::new(source);
    let handle = session.handle();
    for n in 0..1000 {
        let filler = handle.clone();
        tokio::spawn(async move {
            filler
                .send(
                    &format!("fill {n}"),
                    Origin::Player,
                    Duration::from_hours(1),
                )
                .await
        });
    }
    tokio::time::sleep(Duration::from_millis(1)).await;
    let late = tokio::time::timeout(
        Duration::from_millis(100),
        handle.send("late", Origin::Player, Duration::from_millis(10)),
    )
    .await;
    assert_eq!(late.ok(), Some(Outcome::Timeout));
    drop(session);
}

/// A line written at once -- typed, or Lich's -- has an answer too, and it
/// is that line's: it never confirms a command queued after it.
#[tokio::test(start_paused = true)]
async fn an_answer_to_a_line_written_at_once_is_not_a_queued_commands() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.answer("look", b"A room.\n<prompt time=\"101\">&gt;</prompt>\n");
    game.hold_replies();
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let _ = handle.send_typed("look").await;
    let queued = handle.clone();
    let get = tokio::spawn(async move { queued.send("get key", Origin::Player, WAIT).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(game.lines(), ["look", "get key"]);
    game.release_replies();
    assert_eq!(get.await.ok(), Some(Outcome::Timeout));
    running.abort();
}
