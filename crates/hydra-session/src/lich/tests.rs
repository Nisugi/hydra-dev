//! The relay's rules for whose a line is, with no actor behind the handle.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{broadcast, mpsc};

use super::{Attached, LineFrom, Sending, WIRE_CHUNKS, lock};
use crate::claimant::{Claimed, Desk};
use crate::command::Inbox;
use crate::lifecycle::GenerationCell;
use crate::{Event, Origin, Outcome, SessionHandle};

/// No actor answers here, so a line queued for the game waits this long.
const DEADLINE: Duration = Duration::from_millis(10);

/// Around a character with no actor: what the actor is given for the game,
/// and what the player is told.
struct Around {
    inbox: mpsc::Receiver<Inbox>,
    told: broadcast::Receiver<Event>,
}

fn character() -> (SessionHandle, Around) {
    let (sender, inbox) = mpsc::channel(8);
    let (events, told) = broadcast::channel(64);
    let handle = SessionHandle::new(sender, events, GenerationCell::default());
    (handle, Around { inbox, told })
}

impl Around {
    /// The line the actor was given for the game, if any.
    fn for_the_game(&mut self) -> Option<String> {
        match self.inbox.try_recv().ok()? {
            Inbox::Command(envelope) => Some(envelope.line),
            Inbox::Now { line, .. } => Some(line),
            _ => None,
        }
    }

    /// What the player was last told, if anything.
    fn told(&mut self) -> Option<String> {
        let mut last = None;
        while let Ok(event) = self.told.try_recv() {
            if let Event::Notice(notice) = event {
                last = notice.lines().first().cloned();
            }
        }
        last
    }
}

/// `line` typed, when it goes to the game: written at once and answered by
/// the actor, which there is none of here; so typed on a task of its own,
/// and given the time to reach the actor's inbox.
async fn typed_to_the_game(handle: &SessionHandle, line: &'static str) {
    let handle = handle.clone();
    drop(tokio::spawn(async move { handle.send_typed(line).await }));
    tokio::time::sleep(Duration::from_millis(5)).await;
}

/// The desk of a character whose Hydra commands are `.`, remembering what
/// it ran and who sent it.
fn desk(handle: &SessionHandle) -> Arc<Mutex<Vec<(String, Origin)>>> {
    let ran = Arc::new(Mutex::new(Vec::new()));
    let running = Arc::clone(&ran);
    let desk = Desk::new(
        Some('.'),
        Arc::new(move |line: &str, origin: Origin| {
            running.lock().unwrap().push((line.to_owned(), origin));
            Claimed::Done
        }),
    );
    assert!(handle.set_desk(desk));
    ran
}

#[tokio::test]
async fn the_game_bytes_reach_one_lich_per_character() {
    let (handle, _around) = character();
    let door = handle.lich_door();
    let mut lich = door.attach().expect("the first Lich");
    assert!(
        door.attach().is_none(),
        "a second, while the first is attached"
    );
    assert!(handle.lich_running());
    lock(&handle.lich).wire(b"missed");
    // The actor's next turn: it is handed its login, then the game.
    lock(&handle.lich).begin(b"<app char=\"Tester\"/>\n");
    lock(&handle.lich).wire(b"<prompt time=\"1\">&gt;</prompt>\n");
    assert_eq!(
        lich.wire.next().await.as_deref(),
        Some(&b"<app char=\"Tester\"/>\n"[..]),
        "its login first, and nothing from before it was handed one"
    );
    assert_eq!(
        lich.wire.next().await.as_deref(),
        Some(&b"<prompt time=\"1\">&gt;</prompt>\n"[..]),
        "as it came"
    );
    drop(lich);
    assert!(!handle.lich_running());
    assert!(door.attach().is_some(), "another, once the first stopped");
}

/// A Lich claimed while it starts is handed nothing, and the session does
/// not turn to it, until it has connected; what is typed for it waits,
/// and a plain line goes to the game meanwhile, as with no Lich.
#[tokio::test]
async fn a_claimed_lich_is_handed_the_game_once_it_has_begun() {
    let (handle, mut around) = character();
    let door = handle.lich_door();
    let mut lich = door.claim().expect("the first Lich");
    assert!(handle.lich_running(), "claimed");
    assert!(!handle.lich_takes_typing(), "not before it connects");
    assert!(door.attach().is_none(), "one per character");
    assert!(!lock(&handle.lich).waits(), "not before it connects");
    assert!(handle.to_lich(";go2 bank"), "typed for it waits for it");
    typed_to_the_game(&handle, "look").await;
    assert_eq!(
        around.for_the_game().as_deref(),
        Some("look"),
        "a plain line is the game's while Lich starts"
    );
    lock(&handle.lich).wire(b"shown by Hydra alone");

    lich.wire.begin();
    assert!(lock(&handle.lich).waits(), "connected");
    assert!(handle.lich_takes_typing());
    assert_eq!(handle.send_typed("look").await, Outcome::Lich, "Lich's now");
    lock(&handle.lich).begin(b"<app char=\"Tester\"/>\n");
    assert_eq!(
        lich.wire.next().await.as_deref(),
        Some(&b"<app char=\"Tester\"/>\n"[..]),
        "its login first, nothing from while it started"
    );
    assert_eq!(lich.typing.next().await.as_deref(), Some(";go2 bank"));
    assert_eq!(lich.typing.next().await.as_deref(), Some("look"));
}

#[tokio::test]
async fn a_lich_that_falls_behind_is_let_go_not_waited_on() {
    let (handle, _around) = character();
    let Attached { mut wire, .. } = handle.lich_door().attach().expect("the first Lich");
    lock(&handle.lich).begin(b"");
    for _ in 0..=WIRE_CHUNKS {
        lock(&handle.lich).wire(b"x");
    }
    let mut read = 0;
    while wire.next().await.is_some() {
        read += 1;
    }
    assert_eq!(read, WIRE_CHUNKS, "what it had, and then its end");
    assert!(wire.fell_behind());
}

/// The session's end lets its Lich go: the copy ends.
#[tokio::test]
async fn a_session_that_ends_lets_its_lich_go() {
    let (handle, _around) = character();
    let Attached { mut wire, .. } = handle.lich_door().attach().expect("the first Lich");
    lock(&handle.lich).close();
    assert_eq!(wire.next().await, None);
    assert!(!wire.fell_behind());
    assert!(!handle.lich_running());
}

/// `.` is Hydra's; what else the player types is Lich's while it runs;
/// Hydra's own lines reach Lich only with `;`. With no Lich, a `;` line
/// goes nowhere and the player is told, and the rest goes to the game.
#[tokio::test]
async fn the_symbol_and_the_typist_say_whose_a_line_is() {
    let (handle, mut around) = character();
    let ran = desk(&handle);
    let mut lich = handle.lich_door().attach().expect("the first Lich");

    assert_eq!(handle.send_typed(".go2 bank").await, Outcome::Claimed);
    assert_eq!(
        *ran.lock().unwrap(),
        [("go2 bank".to_owned(), Origin::Player)],
        "Hydra's"
    );
    for line in [";e echo 1", "gg"] {
        assert_eq!(handle.send_typed(line).await, Outcome::Lich);
        assert_eq!(lich.typing.next().await.as_deref(), Some(line));
    }
    assert_eq!(around.for_the_game(), None, "both Lich's");
    // Hydra's own lines: `;` for Lich (a relayed `.to Name ;go2 bank`), the
    // rest past it.
    assert_eq!(
        handle.send(";go2 bank", Origin::Player, DEADLINE).await,
        Outcome::Lich
    );
    assert_eq!(lich.typing.next().await.as_deref(), Some(";go2 bank"));
    handle.send("look", Origin::Player, DEADLINE).await;
    assert_eq!(around.for_the_game().as_deref(), Some("look"));

    drop(lich);
    assert_eq!(handle.send_typed(";e echo 2").await, Outcome::Claimed);
    assert_eq!(around.for_the_game(), None, "never the game's");
    assert!(
        around
            .told()
            .is_some_and(|told| told.contains("Lich is not running")),
    );
    typed_to_the_game(&handle, "exp").await;
    assert_eq!(around.for_the_game().as_deref(), Some("exp"), "no Lich");
}

/// A Hydra command Lich writes is Lich's to Hydra's command line, even one
/// Lich says the player typed: the player's own Hydra commands never reach
/// Lich.
#[tokio::test]
async fn a_hydra_command_lich_writes_is_heard_as_lichs() {
    let (handle, mut around) = character();
    let heard = desk(&handle);
    let door = handle.lich_door();
    for from in [LineFrom::Lich, LineFrom::Player] {
        assert_eq!(door.send(".to Baelor look", from).await, Sending::Ran);
    }
    assert_eq!(
        *heard.lock().unwrap(),
        [
            ("to Baelor look".to_owned(), Origin::Lich),
            ("to Baelor look".to_owned(), Origin::Lich),
        ]
    );
    assert_eq!(around.for_the_game(), None);
}

/// A Lich symbol the player chose marks Lich's lines in place of `;`, and
/// `;` is then plain typing: Lich's while it runs, the game's when not.
#[tokio::test]
async fn a_chosen_lich_symbol_marks_lichs_lines() {
    let (handle, mut around) = character();
    let _ran = desk(&handle);
    assert_eq!(handle.lich_symbol(), ';', "Lich's own default");
    assert!(handle.set_lich_symbol(','));
    let mut lich = handle.lich_door().attach().expect("the first Lich");
    assert_eq!(
        handle.send(",go2 bank", Origin::Player, DEADLINE).await,
        Outcome::Lich
    );
    assert_eq!(lich.typing.next().await.as_deref(), Some(",go2 bank"));
    drop(lich);
    assert_eq!(
        handle.send_typed(",go2 bank").await,
        Outcome::Claimed,
        "never the game's"
    );
    assert_eq!(around.for_the_game(), None);
    typed_to_the_game(&handle, ";wave").await;
    assert_eq!(around.for_the_game().as_deref(), Some(";wave"));
}
