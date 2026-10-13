//! The table: sessions side by side, one per account, each stopped without
//! touching the others.
//!
//! Each session's connector hands out `AnsweringSource`s, stand-ins for the
//! game; no test here reaches a live service. Time is paused.

use std::collections::VecDeque;
use std::time::Duration;

use hydra_host::{AddError, Host, SessionId, Who, stop_all};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::{
    ConnectError, Connector, Origin, Outcome, State, StoppedBecause, SupervisedSession,
};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";
const DEADLINE: Duration = Duration::from_secs(5);

/// What each connect returns, in order; past the end, a fatal refusal.
struct Connections(VecDeque<AnsweringSource>);

impl Connector for Connections {
    type Source = AnsweringSource;

    async fn connect(&mut self) -> Result<AnsweringSource, ConnectError> {
        self.0
            .pop_front()
            .ok_or_else(|| ConnectError::fatal("test", "no more connections"))
    }
}

fn who(account: &str, character: &str) -> Who {
    Who {
        account: account.to_owned(),
        character: character.to_owned(),
        game: "GS3".to_owned(),
    }
}

/// A session over `n` connections, each answering `look` (a scripted
/// answer is used once) a few times, and their transcripts.
fn game(n: usize) -> (SupervisedSession<Connections>, Vec<TranscriptHandle>) {
    let mut sources = VecDeque::new();
    let mut transcripts = Vec::new();
    for _ in 0..n {
        let (source, transcript) = AnsweringSource::logged_in(PROMPT);
        for _ in 0..5 {
            transcript.answer(
                "look",
                b"You see nothing.\n<prompt time=\"101\">&gt;</prompt>\n",
            );
        }
        sources.push_back(source);
        transcripts.push(transcript);
    }
    (SupervisedSession::new(Connections(sources)), transcripts)
}

/// Whether the session answers a command.
async fn answers(host: &Host, id: SessionId) -> bool {
    let Some(hosted) = host.get(id) else {
        return false;
    };
    matches!(
        hosted.handle.send("look", Origin::Player, DEADLINE).await,
        Outcome::Confirmed(_)
    )
}

#[tokio::test(start_paused = true)]
async fn sessions_are_added_numbered_and_run_side_by_side() {
    let mut host = Host::new();
    let ids: Vec<SessionId> = [("A1", "One"), ("A2", "Two"), ("A3", "Three")]
        .into_iter()
        .map(|(account, character)| host.add(who(account, character), game(1).0).unwrap())
        .collect();
    assert_eq!(ids, [SessionId(0), SessionId(1), SessionId(2)]);
    for id in ids {
        assert!(answers(&host, id).await);
    }
    let names: Vec<&str> = host
        .sessions()
        .map(|(_, hosted)| hosted.who.character.as_str())
        .collect();
    assert_eq!(names, ["One", "Two", "Three"]);
    let _ = stop_all(host.take_all()).await;
}

#[tokio::test(start_paused = true)]
async fn a_second_character_on_one_account_is_refused() {
    let mut host = Host::new();
    let first = host.add(who("ACCT1", "Nisugi"), game(1).0).unwrap();
    // Accounts compare without case, as the game's do.
    assert_eq!(
        host.add(who("acct1", "Sugiin"), game(1).0),
        Err(AddError::AccountInUse {
            account: "acct1".to_owned(),
            by: "Nisugi".to_owned(),
        })
    );
    // Asked before anything is opened, the answer is the same.
    assert_eq!(
        host.may_add("acct1"),
        Err(AddError::AccountInUse {
            account: "acct1".to_owned(),
            by: "Nisugi".to_owned(),
        })
    );
    assert_eq!(host.may_add("ACCT2"), Ok(()));
    let _ = host.take(first).unwrap().stop().await;
    assert_eq!(host.may_add("ACCT1"), Ok(()));
    let again = host.add(who("ACCT1", "Sugiin"), game(1).0).unwrap();
    assert_ne!(again, first, "an id is never reused");
    let _ = stop_all(host.take_all()).await;
}

#[tokio::test(start_paused = true)]
async fn removing_one_sends_its_quit_and_leaves_the_others_running() {
    let mut host = Host::new();
    let (a_session, a_games) = game(1);
    let (b_session, b_games) = game(1);
    let a = host.add(who("A1", "One"), a_session).unwrap();
    let b = host.add(who("A2", "Two"), b_session).unwrap();
    assert!(answers(&host, a).await && answers(&host, b).await);

    let end = host.take(a).unwrap().stop().await;
    assert!(a_games[0].lines().iter().any(|line| line == "quit"));
    assert_eq!(
        end.map(|e| e.stopped_because),
        Some(StoppedBecause::Cancelled),
        "a removal is a deliberate stop, never a reconnect"
    );
    assert!(host.get(a).is_none());
    assert!(answers(&host, b).await, "the other session is untouched");
    assert!(!b_games[0].lines().iter().any(|line| line == "quit"));
    let _ = stop_all(host.take_all()).await;
}

/// One character's connection killed, the others go on.
#[tokio::test(start_paused = true)]
async fn one_connection_lost_leaves_the_others_as_they_were() {
    let mut host = Host::new();
    let (a_session, a_games) = game(2);
    let (b_session, b_games) = game(1);
    let (c_session, c_games) = game(1);
    let a = host.add(who("A1", "One"), a_session).unwrap();
    let b = host.add(who("A2", "Two"), b_session).unwrap();
    let c = host.add(who("A3", "Three"), c_session).unwrap();
    for id in [a, b, c] {
        assert!(answers(&host, id).await);
    }

    a_games[0].hang_up();
    tokio::time::sleep(Duration::from_millis(100)).await;
    for id in [b, c] {
        let snapshot = host.get(id).unwrap().handle.snapshot().await.unwrap();
        assert_eq!(snapshot.lifecycle, State::Ready);
        assert_eq!(snapshot.generation.0, 0, "still on its first connection");
        assert!(answers(&host, id).await);
    }
    // One reconnects on its own, onto its second connection.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(answers(&host, a).await);
    assert_eq!(a_games[1].lines(), ["look"]);
    assert_eq!(b_games[0].lines(), ["look", "look"].map(str::to_owned));
    assert_eq!(c_games[0].lines(), ["look", "look"].map(str::to_owned));
    let _ = stop_all(host.take_all()).await;
}

#[tokio::test(start_paused = true)]
async fn stopping_all_quits_every_session_in_order() {
    let mut host = Host::new();
    let mut transcripts = Vec::new();
    for (account, character) in [("A1", "One"), ("A2", "Two"), ("A3", "Three")] {
        let (session, games) = game(1);
        host.add(who(account, character), session).unwrap();
        transcripts.extend(games);
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let ended = stop_all(host.take_all()).await;
    assert_eq!(ended.len(), 3);
    assert!(ended.iter().all(Option::is_some));
    for transcript in transcripts {
        assert!(transcript.lines().iter().any(|line| line == "quit"));
    }
    assert_eq!(host.sessions().count(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_session_that_stopped_on_its_own_does_not_hold_its_account() {
    let mut host = Host::new();
    // Nothing to hand out: the login is refused, as a wrong password is.
    let refused = host
        .add(
            who("ACCT1", "Nisugi"),
            SupervisedSession::new(Connections(VecDeque::new())),
        )
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let hosted = host.get(refused).unwrap();
    assert!(!hosted.is_running(), "it stopped by itself");
    assert!(host.add(who("ACCT1", "Nisugi"), game(1).0).is_ok());
    let _ = stop_all(host.take_all()).await;
}

/// Connections that note the thread each connect ran on.
struct Noted {
    sources: VecDeque<AnsweringSource>,
    ran_on: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Connector for Noted {
    type Source = AnsweringSource;

    async fn connect(&mut self) -> Result<AnsweringSource, ConnectError> {
        let thread = std::thread::current();
        self.ran_on
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(thread.name().unwrap_or_default().to_owned());
        self.sources
            .pop_front()
            .ok_or_else(|| ConnectError::fatal("test", "no more connections"))
    }
}

/// A host given a runtime of its own runs its sessions there, not on the
/// runtime that adds them: the session connects on one of its threads, and
/// answers from there.
#[test]
fn a_host_on_a_runtime_of_its_own_runs_its_sessions_there() {
    let game = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("game")
        .enable_all()
        .build()
        .unwrap();
    let main = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    main.block_on(async {
        let (source, transcript) = AnsweringSource::logged_in(PROMPT);
        transcript.answer(
            "look",
            b"You see nothing.\n<prompt time=\"101\">&gt;</prompt>\n",
        );
        let ran_on = std::sync::Arc::default();
        let session = SupervisedSession::new(Noted {
            sources: VecDeque::from([source]),
            ran_on: std::sync::Arc::clone(&ran_on),
        });
        let mut host = Host::on(game.handle().clone());
        let id = host.add(who("A1", "One"), session).unwrap();
        assert!(answers(&host, id).await);
        assert_eq!(*ran_on.lock().unwrap(), ["game"]);
        let _ = stop_all(host.take_all()).await;
    });
}
