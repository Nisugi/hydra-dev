//! A session that outlives its connections: reconnect with backoff, and what
//! stops it.
//!
//! The connector hands out `AnsweringSource`s, stand-ins for the game; no
//! test here reaches a live service. Time is paused, so the backoff ladder
//! runs in no time.

use std::collections::VecDeque;
use std::time::Duration;

use std::sync::Arc;

use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::claimant::{Claimed, Desk, Runner};
use hydra_session::{
    ConnectError, Connector, Event, Farewell, Origin, Outcome, SessionHandle, State,
    StoppedBecause, SupervisedSession, Taker,
};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";
const WAIT: Duration = Duration::from_secs(5);

/// What each connect returns, in order; a connect past the end is refused
/// as fatal, so a test never loops.
struct Scripted {
    next: VecDeque<Result<AnsweringSource, ConnectError>>,
}

impl Connector for Scripted {
    type Source = AnsweringSource;

    async fn connect(&mut self) -> Result<AnsweringSource, ConnectError> {
        self.next
            .pop_front()
            .unwrap_or_else(|| Err(ConnectError::fatal("test", "no more connections")))
    }
}

fn games(n: usize) -> (Scripted, Vec<TranscriptHandle>) {
    let mut next = VecDeque::new();
    let mut handles = Vec::new();
    for _ in 0..n {
        let (source, game) = AnsweringSource::logged_in(PROMPT);
        next.push_back(Ok(source));
        handles.push(game);
    }
    (Scripted { next }, handles)
}

#[tokio::test(start_paused = true)]
async fn a_dropped_connection_is_reopened() {
    let (connector, games) = games(2);
    let session = SupervisedSession::new(connector);
    let handle = session.handle();
    let mut events = handle.subscribe();
    let running = tokio::spawn(session.run());

    // Someone is playing: the drop is worth reconnecting.
    assert_ne!(
        handle.send("look", Origin::Player, WAIT).await,
        Outcome::Dead
    );
    games[0].hang_up();
    tokio::time::sleep(Duration::from_secs(5)).await;

    assert_eq!(
        handle.send("look", Origin::Player, WAIT).await,
        Outcome::Timeout
    );
    assert_eq!(
        games[1].lines(),
        ["look"],
        "the second connection carries it"
    );
    let snapshot = handle.snapshot().await;
    assert_eq!(snapshot.as_ref().map(|s| s.generation.0), Some(1));
    assert_eq!(snapshot.map(|s| s.lifecycle), Some(State::Ready));

    let mut reconnecting = false;
    let mut failed = false;
    while let Ok(event) = events.try_recv() {
        reconnecting |= event == Event::StateChanged(State::Reconnecting);
        failed |= matches!(event, Event::ConnectFailed { attempt: 1, .. });
    }
    assert!(reconnecting && failed);
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn a_command_meant_for_the_old_connection_is_not_sent_on_the_new() {
    let (connector, games) = games(2);
    games[0].hold_replies();
    let session = SupervisedSession::new(connector);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let waiting = tokio::spawn({
        let handle = handle.clone();
        async move { handle.send("look", Origin::Player, WAIT).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    games[0].hang_up();
    assert_eq!(waiting.await.ok(), Some(Outcome::Disconnected));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(games[1].lines().is_empty(), "nothing is re-sent unasked");
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn an_idle_session_that_keeps_dropping_stops() {
    let (connector, games) = games(3);
    let session = SupervisedSession::new(connector);
    let running = tokio::spawn(session.run());

    tokio::time::sleep(Duration::from_millis(100)).await;
    games[0].hang_up();
    tokio::time::sleep(Duration::from_secs(5)).await;
    games[1].hang_up();
    let end = running.await.ok();
    assert_eq!(
        end.map(|e| e.stopped_because),
        Some(StoppedBecause::Unattended)
    );
    assert!(
        games[2].lines().is_empty(),
        "the third connection was never opened"
    );
}

#[tokio::test(start_paused = true)]
async fn a_fatal_connect_error_stops_it_at_once() {
    let connector = Scripted {
        next: VecDeque::from([Err(ConnectError::fatal("login", "bad password"))]),
    };
    let end = Box::pin(SupervisedSession::new(connector).run()).await;
    assert_eq!(
        end.stopped_because,
        StoppedBecause::Fatal(ConnectError::fatal("login", "bad password"))
    );
}

#[tokio::test(start_paused = true)]
async fn a_transient_connect_error_is_retried() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let connector = Scripted {
        next: VecDeque::from([
            Err(ConnectError::transient("connect", "timed out")),
            Ok(source),
        ]),
    };
    let session = SupervisedSession::new(connector);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(
        handle.send("look", Origin::Player, WAIT).await,
        Outcome::Timeout
    );
    assert_eq!(game.lines(), ["look"]);
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn a_quit_while_waiting_to_reconnect_stops_it() {
    let (connector, games) = games(2);
    let session = SupervisedSession::new(connector);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let _ = handle.send("look", Origin::Player, WAIT).await;
    games[0].hang_up();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(handle.quit(WAIT).await, Farewell::Unsent);
    let end = running.await.ok();
    assert_eq!(
        end.map(|e| e.stopped_because),
        Some(StoppedBecause::Cancelled)
    );
    assert!(games[1].lines().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_quit_stops_it_without_reconnecting() {
    let (connector, games) = games(2);
    let session = SupervisedSession::new(connector);
    let handle = session.handle();
    let running = tokio::spawn(session.run());

    let quitting = tokio::spawn({
        let handle = handle.clone();
        async move { handle.quit(Duration::from_secs(10)).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    games[0].hang_up();
    assert_eq!(quitting.await.ok(), Some(Farewell::Acknowledged));
    let end = running.await.ok();
    assert_eq!(
        end.map(|e| e.stopped_because),
        Some(StoppedBecause::Cancelled)
    );
}

/// A session the supervisor ends itself -- here a fatal login -- lets go of
/// the player's Lich as one the game ended does: its copy of the stream
/// ends, so the Lich behind it is stopped rather than left running.
#[tokio::test(start_paused = true)]
async fn a_session_the_supervisor_ends_lets_its_lich_go() {
    let connector = Scripted {
        next: VecDeque::from([Err(ConnectError::fatal("login", "bad password"))]),
    };
    let supervised = SupervisedSession::new(connector);
    let handle = supervised.handle();
    let mut lich = handle.lich_door().attach().expect("a Lich");
    assert!(handle.lich_running());
    let _ = Box::pin(supervised.run()).await;
    assert!(!handle.lich_running(), "let go");
    let ended =
        tokio::time::timeout(WAIT, async { while lich.wire.next().await.is_some() {} }).await;
    assert!(ended.is_ok(), "its copy of the stream ended");
}

/// A login that never finishes, as one stuck on a slow server.
struct Stuck;

impl Connector for Stuck {
    type Source = AnsweringSource;

    async fn connect(&mut self) -> Result<AnsweringSource, ConnectError> {
        std::future::pending().await
    }
}

/// While it is still connecting, the session answers: what it knows is
/// given, a command is told there is no connection, and a quit stops it at
/// once rather than when the login gives up.
#[tokio::test(start_paused = true)]
async fn it_answers_while_still_connecting() {
    let session = SupervisedSession::new(Stuck);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    let quick = Duration::from_secs(1);
    assert!(
        tokio::time::timeout(quick, handle.snapshot())
            .await
            .is_ok_and(|s| s.is_some()),
        "its snapshot"
    );
    assert_eq!(
        handle.send("look", Origin::Player, quick).await,
        Outcome::Disconnected
    );
    assert_eq!(
        tokio::time::timeout(quick, handle.quit(WAIT)).await.ok(),
        Some(Farewell::Unsent)
    );
    let end = tokio::time::timeout(quick, running)
        .await
        .ok()
        .and_then(Result::ok);
    assert_eq!(
        end.map(|e| e.stopped_because),
        Some(StoppedBecause::Cancelled)
    );
}

/// A connector that never answers: the session waits in its connect.
struct Silent;

impl Connector for Silent {
    type Source = AnsweringSource;

    async fn connect(&mut self) -> Result<AnsweringSource, ConnectError> {
        std::future::pending().await
    }
}

/// A connector that panics.
struct Panics;

impl Connector for Panics {
    type Source = AnsweringSource;

    #[expect(clippy::panic, reason = "the panic is what is tested")]
    async fn connect(&mut self) -> Result<AnsweringSource, ConnectError> {
        panic!("a bug in the connector")
    }
}

/// A session's task aborted from outside, as a host does with one that
/// will not stop, lets go of its Lich all the same.
#[tokio::test(start_paused = true)]
async fn an_aborted_session_lets_its_lich_go() {
    let supervised = SupervisedSession::new(Silent);
    let handle = supervised.handle();
    let _lich = handle.lich_door().attach().expect("a Lich");
    let running = tokio::spawn(supervised.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    running.abort();
    let _ = running.await;
    assert!(!handle.lich_running(), "let go");
}

/// A session that panicked lets go of its Lich all the same.
#[tokio::test(start_paused = true)]
async fn a_session_that_panicked_lets_its_lich_go() {
    let supervised = SupervisedSession::new(Panics);
    let handle = supervised.handle();
    let _lich = handle.lich_door().attach().expect("a Lich");
    let ended = tokio::spawn(supervised.run()).await;
    assert!(ended.is_err(), "it panicked");
    assert!(!handle.lich_running(), "let go");
}

/// A desk and a taker installed on `handle` that each hold it, as the
/// binary's commands and caster do; the mark they hold counts who still
/// has them.
fn install_holding(handle: &SessionHandle) -> Arc<()> {
    let mark = Arc::new(());
    let (held, kept) = (handle.clone(), Arc::clone(&mark));
    let runner: Runner = Arc::new(move |_: &str, _: Origin| {
        let _ = (&held, &kept);
        Claimed::Done
    });
    assert!(handle.set_desk(Desk::new(None, runner)));
    let (held, kept) = (handle.clone(), Arc::clone(&mark));
    let taker: Taker = Arc::new(move |_: &str| {
        let _ = (&held, &kept);
        false
    });
    assert!(handle.set_taker(taker));
    assert_eq!(Arc::strong_count(&mark), 3, "the desk's and the taker's");
    mark
}

/// A session the supervisor ends lets go of the desk and the taker, which
/// hold its handle, so it does not outlive itself; nothing is installed on
/// it again.
#[tokio::test(start_paused = true)]
async fn an_ended_session_lets_go_of_what_holds_its_handle() {
    let connector = Scripted {
        next: VecDeque::from([Err(ConnectError::fatal("login", "bad password"))]),
    };
    let supervised = SupervisedSession::new(connector);
    let handle = supervised.handle();
    let mark = install_holding(&handle);
    assert_eq!(handle.symbol(), Some('.'));
    let _ = Box::pin(supervised.run()).await;
    assert_eq!(Arc::strong_count(&mark), 1, "let go");
    assert_eq!(handle.symbol(), None, "no desk");
    let runner: Runner = Arc::new(|_: &str, _: Origin| Claimed::Done);
    assert!(!handle.set_desk(Desk::new(None, runner)), "none again");
}

/// An aborted session, and one that panicked, let go of them all the same.
#[tokio::test(start_paused = true)]
async fn an_aborted_or_panicked_session_lets_go_of_what_holds_its_handle() {
    let supervised = SupervisedSession::new(Silent);
    let mark = install_holding(&supervised.handle());
    let running = tokio::spawn(supervised.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    running.abort();
    let _ = running.await;
    assert_eq!(Arc::strong_count(&mark), 1, "aborted, let go");

    let supervised = SupervisedSession::new(Panics);
    let mark = install_holding(&supervised.handle());
    let ended = tokio::spawn(supervised.run()).await;
    assert!(ended.is_err(), "it panicked");
    assert_eq!(Arc::strong_count(&mark), 1, "panicked, let go");
}

/// Once the session has ended, no Lich attaches to it again: it would wait
/// for a game that is gone.
#[tokio::test(start_paused = true)]
async fn no_lich_attaches_to_an_ended_session() {
    let connector = Scripted {
        next: VecDeque::from([Err(ConnectError::fatal("login", "bad password"))]),
    };
    let supervised = SupervisedSession::new(connector);
    let handle = supervised.handle();
    let _ = Box::pin(supervised.run()).await;
    let door = handle.lich_door();
    assert!(door.attach().is_none());
    assert!(door.session_over());
}
