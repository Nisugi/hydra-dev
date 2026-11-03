//! The player's Lich against a session's actor on a scripted game: its
//! lines written at once, a Lich started late handed a login built from the
//! model, and nothing sent once the session has ended.
//!
//! No test here reaches a live service: the game is an `AnsweringSource`,
//! and time is paused.

use std::time::Duration;

use hydra_net::AnsweringSource;
use hydra_session::lich::{LineFrom, Sending};
use hydra_session::{Event, Origin, Outcome, Session};

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";
const WAIT: Duration = Duration::from_secs(5);

/// Lich keeps its own pace: its line is written while the player's command
/// still waits for its prompt, and the window says whose it was.
#[tokio::test(start_paused = true)]
async fn a_lich_line_is_written_at_once_past_the_queue() {
    let (source, game) = AnsweringSource::new(PROMPT);
    game.hold_replies();
    let session = Session::new(source);
    let handle = session.handle();
    let mut events = handle.subscribe();
    let running = tokio::spawn(session.run());

    let waiting = {
        let handle = handle.clone();
        tokio::spawn(async move { handle.send("look", Origin::Player, WAIT).await })
    };
    tokio::time::sleep(Duration::from_millis(10)).await;
    let door = handle.lich_door();
    assert_eq!(door.send("stand", LineFrom::Lich).await, Sending::Sent);
    assert_eq!(door.send("exp", LineFrom::Player).await, Sending::Sent);
    assert_eq!(game.lines(), ["look", "stand", "exp"]);
    let sent: Vec<(String, Origin)> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            Event::Sent { line, origin } => Some((line, origin)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sent,
        [
            ("look".to_owned(), Origin::Player),
            ("stand".to_owned(), Origin::Lich),
            ("exp".to_owned(), Origin::Player),
        ]
    );
    game.release_replies();
    assert_ne!(waiting.await.unwrap(), Outcome::Dead);
    running.abort();
}

/// A Lich attached after the game named the character is handed, at the
/// actor's next turn, a login with who and where it is and what it holds,
/// and none of the game's text; then the live stream.
#[tokio::test(start_paused = true)]
async fn a_lich_started_late_is_told_who_and_where_first() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    game.say(
        b"<app char=\"Tester\" game=\"GS3\"/>\n\
          <nav rm=\"7\"/><streamWindow id='room' title='Room' subtitle=\" - [Town Square]\"/>\n\
          <left exist=\"41\" noun=\"gem\">a blue gem</left><right>Empty</right>\n\
          A kobold shuffles past.\n\
          <prompt time=\"101\">&gt;</prompt>\n",
    );
    tokio::time::sleep(Duration::from_secs(1)).await;

    let mut lich = handle.lich_door().attach().expect("a Lich");
    assert!(handle.lich_running());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let login = String::from_utf8(lich.wire.next().await.expect("its login")).unwrap();
    for told in ["char=\"Tester\"", "rm=\"7\"", "noun=\"gem\"", "<prompt"] {
        assert!(login.contains(told), "{told} in {login}");
    }
    assert!(!login.contains("kobold"), "not the game's text: {login}");

    game.say(b"A kobold returns.\n");
    let next = lich.wire.next().await.expect("the live stream");
    assert_eq!(next, b"A kobold returns.\n");
    running.abort();
}

/// A Lich attached before the game speaks is handed nothing made up: the
/// login itself is still to come, as it came.
#[tokio::test(start_paused = true)]
async fn a_lich_started_first_sees_the_login_as_it_came() {
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let mut lich = handle.lich_door().attach().expect("a Lich");
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    game.say(b"<app char=\"Tester\" game=\"GS3\"/>\n");
    let first = lich.wire.next().await.expect("the game's first bytes");
    assert_eq!(first, b"<app char=\"Tester\" game=\"GS3\"/>\n");
    running.abort();
}

/// Hydra's creature tags are for the story alone: Lich's copy of a line
/// naming a creature is the game's, byte for byte.
#[tokio::test(start_paused = true)]
async fn lich_sees_nothing_of_the_creature_tags() {
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let mut lich = handle.lich_door().attach().expect("a Lich");
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let said: &[u8] = b"<crtrStatus exist=\"123\" health=\"50\" maxhealth=\"100\" hostile=\"1\"/>You see <a exist=\"123\" noun=\"troll\">a troll</a> here.\n";
    game.say(said);
    let first = lich.wire.next().await.expect("the game's bytes");
    assert_eq!(first, said);
    running.abort();
}

/// Once the session has ended, Lich's lines are lost, not held for a
/// connection that will never come, and its copy of the game ends.
#[tokio::test(start_paused = true)]
async fn nothing_is_sent_once_the_session_has_ended() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let mut lich = handle.lich_door().attach().expect("a Lich");
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    game.hang_up();
    let _ = running.await;
    while lich.wire.next().await.is_some() {}
    assert!(!lich.wire.fell_behind());
    assert!(!handle.lich_running());
    assert_eq!(
        handle.lich_door().send("look", LineFrom::Lich).await,
        Sending::Lost
    );
}

/// A script's quick bar, written by the player's Lich as its own (after a
/// line it marked as the game's), reaches the model and the windows: the
/// bar, and the switch to it. What Lich passes on from the game is not
/// folded in again.
#[tokio::test(start_paused = true)]
async fn a_scripts_dialog_reaches_the_model() {
    let (source, _game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let mut events = handle.subscribe();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;

    let door = handle.lich_door();
    door.show(b"\x1f<openDialog id='gamebar' location='quickBar'><dialogData id='gamebar'><link id='x' value='x' cmd='x'/></dialogData></openDialog>\n");
    door.show(b"<openDialog id=\"quick-foreach-1\" location=\"quickBar\" title=\"foreach\"><dialogData id=\"quick-foreach-1\" clear=\"true\"><label id=\"s\" value=\"Running\"/><sep/><link id=\"k\" value=\"stop\" cmd=\";kill foreach\"/></dialogData></openDialog><switchQuickBar id=\"quick-foreach-1\" />\n");
    tokio::time::sleep(Duration::from_millis(10)).await;

    let state = handle.snapshot().await.expect("a snapshot").state;
    let bar = state
        .dialogs
        .get("quick-foreach-1")
        .expect("the script's bar");
    assert_eq!(bar.location(), Some("quickBar"));
    assert_eq!(bar.parts.len(), 3);
    assert!(bar.scripted, "a script's, its links the player's own");
    assert_eq!(state.dialogs.quick_bar.as_deref(), Some("quick-foreach-1"));
    assert!(
        state.dialogs.get("gamebar").is_none(),
        "the game's, not Lich's"
    );
    // A script's timer, the same way.
    door.show(b"<vellumTimer id='cata' value='1764904999'/>\n");
    tokio::time::sleep(Duration::from_millis(10)).await;
    let timers = handle.snapshot().await.expect("a snapshot").state;
    assert_eq!(timers.custom_timers.get("cata"), Some(1_764_904_999));
    let switched = std::iter::from_fn(|| events.try_recv().ok()).any(|event| {
        matches!(&event, Event::Frame(frame)
            if matches!(**frame, hydra_protocol::Frame::QuickbarSwitch { ref id } if id == "quick-foreach-1"))
    });
    assert!(switched, "published for the windows");
    running.abort();
}

/// With Lich reading what is typed, a quit is handed to it, not sent: Lich
/// stops its scripts and saves, then passes the quit on, and the session
/// ends as the game closes, its waiter told so.
#[tokio::test(start_paused = true)]
async fn a_quit_goes_through_lich_first() {
    use hydra_session::command::Farewell;
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    let mut lich = handle.lich_door().attach().expect("a Lich");
    tokio::time::sleep(Duration::from_millis(10)).await;

    let quitting = tokio::spawn({
        let handle = handle.clone();
        async move { handle.quit(Duration::from_secs(10)).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        lich.typing.next().await.as_deref(),
        Some("quit"),
        "Lich's to pass on"
    );
    assert!(
        game.lines().is_empty(),
        "not sent past Lich: {:?}",
        game.lines()
    );

    // Lich's scripts stop and it saves, however long that takes.
    tokio::time::sleep(Duration::from_secs(20)).await;
    let door = handle.lich_door();
    assert_eq!(door.send("quit", LineFrom::Player).await, Sending::Sent);
    assert_eq!(game.lines(), ["quit"]);
    game.hang_up();
    assert_eq!(quitting.await.ok(), Some(Farewell::Acknowledged));
    let _ = running.await;
}

/// A Lich handed a quit that never passes it on: the quit is sent here
/// once Lich's turn is over, and the session ends all the same.
#[tokio::test(start_paused = true)]
async fn a_quit_lich_never_passes_on_is_sent_after_its_turn() {
    use hydra_session::actor::LICH_QUIT;
    use hydra_session::command::Farewell;
    let (source, game) = AnsweringSource::new(PROMPT);
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    let _lich = handle.lich_door().attach().expect("a Lich");
    tokio::time::sleep(Duration::from_millis(10)).await;

    let quitting = tokio::spawn({
        let handle = handle.clone();
        async move { handle.quit(Duration::from_secs(10)).await }
    });
    tokio::time::sleep(LICH_QUIT.saturating_sub(Duration::from_secs(1))).await;
    assert!(game.lines().is_empty(), "still Lich's turn");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(game.lines(), ["quit"], "sent here");
    game.hang_up();
    assert_eq!(quitting.await.ok(), Some(Farewell::Acknowledged));
    let _ = running.await;
}
