//! The Lich relay (`hydra_lich::relay`) against a scripted game.
//!
//! A stand-in for Lich in pipe mode (`fixtures/standin_lich.rb`), which does
//! what the relay relies on and nothing of Lich's engine, run by the Ruby on
//! this machine. The player's real Lich is `the_real_lich`, ignored unless
//! asked for: it needs a Lich checkout. No test here reaches a live service.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hydra_lich::{Ended, Launch, find_ruby, run};
use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_protocol::Frame;
use hydra_session::lich::Mark;
use hydra_session::{Event, Origin, Outcome, Session, SessionHandle, State};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

/// Long enough for Ruby to start, and for the real Lich to start offline.
const DEADLINE: Duration = Duration::from_secs(90);

/// What the game says as it names the character, as a login does: who,
/// which game, where, and what is in hand, and a prompt. A Lich handed the
/// game after it is handed a login built from this (`GameState::login`).
const NAMED: &str = "<playerID id='5'/><settingsInfo instance='GS4'/>\
    <app char=\"Tester\" game=\"Prime\"/>\n\
    <nav rm='7'/><streamWindow id='room' subtitle=' - [Town Square]'/>\
    <left exist=\"1\" noun=\"gem\">a gem</left>\n\
    <prompt time=\"2\">&gt;</prompt>\n";

/// A character whose Lich is `launch`, claimed as the character starts and
/// handed the game once it connects.
struct Character {
    handle: SessionHandle,
    transcript: TranscriptHandle,
    events: broadcast::Receiver<Event>,
    stop: CancellationToken,
    relay: tokio::task::JoinHandle<Ended>,
}

impl Character {
    /// The game answers each of `answers`' commands with its bytes, and the
    /// rest with a prompt.
    fn start(launch: Launch, answers: &[(&str, &[u8])]) -> Self {
        let (source, transcript) =
            AnsweringSource::logged_in(b"<prompt time=\"1\">&gt;</prompt>\n");
        transcript.say(NAMED.as_bytes());
        for (command, reply) in answers {
            transcript.answer(command, reply);
        }
        let session = Session::new(source);
        let handle = session.handle();
        let events = handle.subscribe();
        let stop = CancellationToken::new();
        // Claimed here, before the actor runs and the login comes; handed
        // the game once Ruby has started it and it has connected.
        let relay = tokio::spawn(run(handle.lich_door(), launch, stop.clone()));
        tokio::spawn(session.run());
        Self {
            handle,
            transcript,
            events,
            stop,
            relay,
        }
    }

    /// A character already logged in, named, and in a room, when its Lich
    /// starts, as when the player switches Lich on mid-session.
    async fn start_late(launch: Launch) -> Option<Self> {
        let (source, transcript) =
            AnsweringSource::logged_in(b"<prompt time=\"1\">&gt;</prompt>\n");
        let session = Session::new(source);
        let handle = session.handle();
        let mut events = handle.subscribe();
        tokio::spawn(session.run());
        let ready = async {
            loop {
                match events.recv().await {
                    Ok(Event::StateChanged(State::Ready)) => return true,
                    Err(broadcast::error::RecvError::Closed) => return false,
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                }
            }
        };
        if !tokio::time::timeout(DEADLINE, ready).await.ok()? {
            return None;
        }
        // The game names the character, as a login does, so a Lich started
        // now has something to be told (`GameState::login`).
        transcript.answer("look", NAMED.as_bytes());
        let _ = handle.send("look", Origin::Player, DEADLINE).await;
        // What Lich does is read from here on.
        let events = events.resubscribe();
        let stop = CancellationToken::new();
        let relay = tokio::spawn(run(handle.lich_door(), launch, stop.clone()));
        Some(Self {
            handle,
            transcript,
            events,
            stop,
            relay,
        })
    }

    /// The player types `line` at a window.
    async fn types(&self, line: &str) -> Outcome {
        self.handle.send_typed(line).await
    }

    /// The first event `wanted` finds something in, from here on.
    async fn next<T>(&mut self, mut wanted: impl FnMut(Event) -> Option<T>) -> Option<T> {
        tokio::time::timeout(DEADLINE, async {
            loop {
                match self.events.recv().await {
                    Ok(event) => {
                        if let Some(found) = wanted(event) {
                            return Some(found);
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return None,
                }
            }
        })
        .await
        .ok()
        .flatten()
    }

    /// Who sent `line` to the game, once it has been sent.
    async fn sent(&mut self, line: &str) -> Option<Origin> {
        self.next(|event| match event {
            Event::Sent {
                line: sent, origin, ..
            } if sent == line => Some(origin),
            _ => None,
        })
        .await
    }

    /// The text lines Lich shows, from here on until one says `words`.
    async fn shown_until(&mut self, words: &str) -> Vec<(String, Mark)> {
        let mut shown = Vec::new();
        self.next(|event| match event {
            Event::LichShown { frame, mark } => match *frame {
                Frame::Text(text) if !text.content.trim().is_empty() => {
                    let found = text.content.contains(words);
                    shown.push((text.content, mark));
                    found.then_some(())
                }
                _ => None,
            },
            _ => None,
        })
        .await;
        shown
    }

    async fn stop(self) -> Option<Ended> {
        self.stop.cancel();
        tokio::time::timeout(DEADLINE, self.relay).await.ok()?.ok()
    }
}

fn standin(ruby: PathBuf) -> Launch {
    Launch {
        ruby,
        lich: Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/standin_lich.rb"),
        args: Vec::new(),
        env: Vec::new(),
        // The stand-in that stalls is killed soon after: no test waits out a
        // player's Lich's full minute.
        stop_within: Duration::from_secs(5),
    }
}

/// Lich takes the relay as its game: it is handed a login once it connects,
/// and its script's line goes to the game as Lich's. What the player types goes to
/// it: a `;` line starts one of its scripts, and a plain one meets its alias
/// and goes to the game as the player's. It stops when asked. Hydra's symbol
/// is its default, `.`, so Lich's `;` is Lich's (the shared-symbol warning
/// is tested in `relay.rs` itself).
#[tokio::test(flavor = "multi_thread")]
async fn lich_takes_hydra_as_its_game() {
    let Some(ruby) = ruby() else {
        return;
    };
    let mut character = Character::start(standin(ruby), &[]);

    // Put once the login's prompt reached Lich: the copy missed nothing.
    assert_eq!(character.sent("look").await, Some(Origin::Lich));
    // Pipe mode's `unknown`, put back.
    assert_eq!(
        character.sent("frontend stormfront").await,
        Some(Origin::Lich)
    );

    // No Hydra commands run here, so `;` is Lich's.
    assert_eq!(character.types(";put look around").await, Outcome::Lich);
    assert_eq!(character.sent("look around").await, Some(Origin::Lich));
    assert_eq!(character.types("gg").await, Outcome::Lich, "Lich's");
    assert_eq!(character.sent("get gem").await, Some(Origin::Player));

    assert_eq!(
        character.transcript.lines(),
        ["look", "frontend stormfront", "look around", "get gem"]
    );
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// What Lich shows reaches the windows: the game's text, less the line it
/// hid, and what its script says. The stand-in marks nothing.
#[tokio::test(flavor = "multi_thread")]
async fn what_lich_shows_reaches_the_windows() {
    let Some(ruby) = ruby() else {
        return;
    };
    let look = b"The room.
A line to hide me.
<prompt time=\"2\">&gt;</prompt>
";
    // Its script looks once it has seen the login's prompt.
    let mut character = Character::start(standin(ruby), &[("look", look)]);
    let shown = character.shown_until("The room").await;
    assert_eq!(shown.last(), Some(&("The room.".to_owned(), Mark::Unsure)));
    character.types(";echo Hello from Lich.").await;
    let shown = character.shown_until("Hello").await;
    assert_eq!(
        shown,
        [("Hello from Lich.".to_owned(), Mark::Unsure)],
        "the hidden line never"
    );
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// A Lich started once the character is logged in is handed a login built
/// from what the session knows: it sees that login's prompt, and its script
/// looks.
#[tokio::test(flavor = "multi_thread")]
async fn a_lich_started_late_is_handed_a_login() {
    let Some(ruby) = ruby() else {
        return;
    };
    let mut character = Character::start_late(standin(ruby))
        .await
        .expect("logged in");
    assert_eq!(character.sent("look").await, Some(Origin::Lich));
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// One Lich per character: a second is refused while the first runs.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_lich_for_a_character_is_refused() {
    let Some(ruby) = ruby() else {
        return;
    };
    let character = Character::start(standin(ruby.clone()), &[]);
    let door = character.handle.lich_door();
    let second = run(door, standin(ruby), CancellationToken::new()).await;
    assert_eq!(second, Ended::Busy);
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// A Lich that stops reading, its game and its standard input, as one whose
/// script's hook never returns, is still stopped when asked: the relay's
/// writes to it never hold up its stop. What the player types for it, 3 MB,
/// is more than its standard input's pipe holds, so a write to it waits for
/// ever, and a relay that waited on that write would hang. (The game's side
/// is the same writer, `feed`, tested on its own in `relay.rs`: flooding it
/// through the scripted game here runs the session's actor for a minute
/// without yielding, which starves the relay and proves nothing.)
#[tokio::test(flavor = "multi_thread")]
async fn a_lich_that_stops_reading_is_still_stopped() {
    let Some(ruby) = ruby() else {
        return;
    };
    let mut launch = standin(ruby);
    launch.env.push(("STANDIN_STALL".into(), "1".into()));
    let mut character = Character::start(launch, &[]);
    // It has acted, and reads nothing more.
    assert_eq!(character.sent("look").await, Some(Origin::Lich));
    let long = format!("say {}", "x".repeat(100_000));
    for _ in 0..30 {
        assert_eq!(character.types(&long).await, Outcome::Lich);
    }
    let ended = tokio::time::timeout(Duration::from_secs(30), character.stop())
        .await
        .expect("the relay ends once stopped");
    assert_eq!(ended, Some(Ended::Stopped));
}

/// While Lich starts, the windows show the game's own text: they turn to
/// Lich's only once it has connected, which this one never does. It is
/// claimed all the same: no second starts beside it.
#[tokio::test(flavor = "multi_thread")]
async fn the_windows_turn_to_lich_only_once_it_connects() {
    let Some(ruby) = ruby() else {
        return;
    };
    let mut launch = standin(ruby);
    launch.lich = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/never_connects.rb");
    let mut character = Character::start(launch, &[]);
    let begun = tokio::time::timeout(
        Duration::from_secs(3),
        character.next(|event| matches!(event, Event::LichBegun { .. }).then_some(())),
    )
    .await;
    assert!(begun.is_err(), "turned to a Lich that never connected");
    assert!(character.handle.lich_running(), "claimed");
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// Lines typed for a Lich that never took them -- here, one stopped before
/// it ever connected -- are said, not silently lost.
#[tokio::test(flavor = "multi_thread")]
async fn lines_a_lich_never_took_are_said() {
    let Some(ruby) = ruby() else {
        return;
    };
    let mut launch = standin(ruby);
    launch.lich = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/never_connects.rb");
    let mut character = Character::start(launch, &[]);
    assert_eq!(character.types(";go2 bank").await, Outcome::Lich);
    let stop = character.stop.clone();
    stop.cancel();
    let said = character
        .next(|event| match event {
            Event::Notice(notice)
                if notice
                    .lines()
                    .iter()
                    .any(|line| line.contains("never given")) =>
            {
                Some(notice.lines().to_vec())
            }
            _ => None,
        })
        .await
        .unwrap_or_default();
    assert!(
        said.iter().any(|line| line.contains(";go2 bank")),
        "{said:?}"
    );
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// Lines typed for a Lich that connected and then stopped reading are said
/// once it is stopped: those it was never given are not silently lost.
#[tokio::test(flavor = "multi_thread")]
async fn lines_a_hung_lich_never_read_are_said() {
    let Some(ruby) = ruby() else {
        return;
    };
    let mut launch = standin(ruby);
    launch.env.push(("STANDIN_STALL".into(), "1".into()));
    let mut character = Character::start(launch, &[]);
    // It has acted, and reads nothing more.
    assert_eq!(character.sent("look").await, Some(Origin::Lich));
    let long = format!("say {}", "x".repeat(100_000));
    for _ in 0..3 {
        assert_eq!(character.types(&long).await, Outcome::Lich);
    }
    assert_eq!(character.types(";go2 bank").await, Outcome::Lich);
    character.stop.cancel();
    let said = character
        .next(|event| match event {
            Event::Notice(notice)
                if notice
                    .lines()
                    .iter()
                    .any(|line| line.contains("never given")) =>
            {
                Some(notice.lines().to_vec())
            }
            _ => None,
        })
        .await
        .unwrap_or_default();
    assert!(
        said.iter().any(|line| line.trim() == ";go2 bank"),
        "{:?}",
        said.iter().map(String::len).collect::<Vec<_>>()
    );
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// The Ruby that runs the stand-in, or `None` on a machine with none, said
/// on the test's output: a test given none checks nothing and passes.
fn ruby() -> Option<PathBuf> {
    let found = find_ruby();
    if found.is_none() {
        eprintln!("skipped: no Ruby on this machine to run the stand-in Lich");
    }
    found
}

/// The player's own Lich, offline. Run it with the checkout's folder:
///
/// ```text
/// HYDRA_TEST_LICH=C:\path\to\lich-5 cargo test -p hydra-lich --test relay -- --ignored
/// ```
///
/// It runs from a fresh home in a temporary folder, never the checkout's
/// own, and with a proxy that refuses, since Lich reaches GitHub at every
/// login.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a Lich checkout: HYDRA_TEST_LICH"]
async fn the_real_lich() {
    let ruby = find_ruby().expect("Ruby");
    let lich = PathBuf::from(std::env::var_os("HYDRA_TEST_LICH").expect("HYDRA_TEST_LICH"));
    let home = std::env::temp_dir().join(format!("hydra-lich-relay-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mut args = vec![OsString::from(format!(
        "--lib={}",
        lich.join("lib").display()
    ))];
    for name in ["home", "data", "temp", "scripts", "maps", "logs", "backup"] {
        let folder = if name == "home" {
            home.clone()
        } else {
            home.join(name)
        };
        std::fs::create_dir_all(&folder).unwrap();
        args.push(OsString::from(format!("--{name}={}", folder.display())));
    }
    let refuse = OsString::from("http://127.0.0.1:9");
    // Started once the character is logged in, so it is handed the login.
    let mut character = Character::start_late(Launch {
        ruby,
        lich: lich.join("lich.rbw"),
        args,
        env: vec![
            ("https_proxy".into(), refuse.clone()),
            ("http_proxy".into(), refuse),
        ],
        stop_within: hydra_lich::STOP_DEADLINE,
    })
    .await
    .expect("logged in");

    // Lich has read the login it was handed once it answers its `<app>`;
    // it starts before its parser catches up, and runs what is typed
    // meanwhile.
    assert_eq!(
        character.sent("_flag Display Inventory Boxes 1").await,
        Some(Origin::Lich)
    );
    // No Hydra commands run here, so `;` is Lich's.
    character.types(r#";e put "frontend #{$frontend}""#).await;
    assert_eq!(
        character.sent("frontend stormfront").await,
        Some(Origin::Lich)
    );
    character.types("exp").await;
    assert_eq!(character.sent("exp").await, Some(Origin::Player));
    // It knows the character from the login it was handed: who, which
    // game, where, and what is in hand. Asked until it says, since loading
    // its game's modules after the first line takes it seconds.
    let mut said = None;
    for _ in 0..30 {
        character
            .types(r#";e put "is #{XMLData.name} #{XMLData.game} #{XMLData.room_id} #{GameObj.left_hand.noun}""#)
            .await;
        said = character
            .next(|event| match event {
                Event::Sent { line, .. } if line.starts_with("is ") => Some(line),
                _ => None,
            })
            .await;
        if said.as_deref() == Some("is Tester GSIV 7 gem") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    assert_eq!(said.as_deref(), Some("is Tester GSIV 7 gem"));
    // What its script shows reaches the windows.
    character.types(r#";e respond "Hello from Lich.""#).await;
    let shown = character.shown_until("Hello from Lich.").await;
    assert!(
        shown
            .last()
            .is_some_and(|(line, _)| line.contains("Hello from Lich.")),
        "{shown:?}"
    );
    assert_eq!(character.stop().await, Some(Ended::Stopped));
    let _ = std::fs::remove_dir_all(&home);
}

/// The real Lich at `lich`, started once the character is logged in,
/// offline, from a fresh home named by `tag`; once it has read its login and
/// loaded its game's modules. `None` when it cannot start.
async fn real_lich_late(lich: &Path, tag: &str) -> Option<Character> {
    let home = std::env::temp_dir().join(format!("hydra-lich-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mut args = vec![OsString::from(format!(
        "--lib={}",
        lich.join("lib").display()
    ))];
    for name in ["home", "data", "temp", "scripts", "maps", "logs", "backup"] {
        let folder = if name == "home" {
            home.clone()
        } else {
            home.join(name)
        };
        std::fs::create_dir_all(&folder).ok()?;
        args.push(OsString::from(format!("--{name}={}", folder.display())));
    }
    let refuse = OsString::from("http://127.0.0.1:9");
    let mut character = Character::start_late(Launch {
        ruby: find_ruby()?,
        lich: lich.join("lich.rbw"),
        args,
        env: vec![
            ("https_proxy".into(), refuse.clone()),
            ("http_proxy".into(), refuse),
        ],
        stop_within: hydra_lich::STOP_DEADLINE,
    })
    .await?;
    assert_eq!(
        character.sent("_flag Display Inventory Boxes 1").await,
        Some(Origin::Lich)
    );
    tokio::time::sleep(Duration::from_secs(10)).await;
    Some(character)
}

/// How long a line the game says takes to come back through Lich, shown:
/// printed, for a person to read. Run with `--ignored --nocapture`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, not a test"]
async fn measure_the_round_trip_through_lich() {
    let ruby = find_ruby().expect("Ruby");
    // The real Lich when `HYDRA_TEST_LICH` names one, else the stand-in.
    let mut character = if let Some(lich) = std::env::var_os("HYDRA_TEST_LICH") {
        real_lich_late(Path::new(&lich), "measure")
            .await
            .expect("the real Lich")
    } else {
        let mut character = Character::start(standin(ruby), &[]);
        assert_eq!(character.sent("look").await, Some(Origin::Lich));
        character
    };
    let mut took = Vec::new();
    for n in 0..40 {
        let line = format!("Line {n} of the game.");
        let said = std::time::Instant::now();
        character
            .transcript
            .say(format!("{line}\r\n<prompt time=\"3\">&gt;</prompt>\r\n").as_bytes());
        character.shown_until(&line).await;
        took.push(said.elapsed());
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    took.sort();
    println!(
        "round trip through Lich: median {:?}, slowest {:?}",
        took[took.len() / 2],
        took[took.len() - 1]
    );
    let mut typed = Vec::new();
    for n in 0..20 {
        let line = format!("say typed {n}");
        let at = std::time::Instant::now();
        character.types(&line).await;
        assert_eq!(character.sent(&line).await, Some(Origin::Player));
        typed.push(at.elapsed());
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    typed.sort();
    println!(
        "typed through Lich to the game: median {:?}, slowest {:?}",
        typed[typed.len() / 2],
        typed[typed.len() - 1]
    );
    assert_eq!(character.stop().await, Some(Ended::Stopped));
}

/// `look` held down on key repeat, ~30 a second, each
/// answered with a whole room. How long after the last key the last room is
/// shown: through the real Lich when `HYDRA_TEST_LICH` names one (offline,
/// from a fresh home), else through Hydra alone. Run with `--ignored
/// --nocapture`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, not a test"]
async fn measure_looks_on_key_repeat() {
    const LOOKS: usize = 30;
    let room = include_str!("../../hydra-protocol/tests/fixtures/room_populated.xml");
    let answer = |n: usize| format!("{room}\nLook number {n}.\n<prompt time=\"5\">&gt;</prompt>\n");
    let lich = std::env::var_os("HYDRA_TEST_LICH").map(PathBuf::from);
    let (handle, transcript, mut events) = if let Some(lich) = &lich {
        let character = real_lich_late(lich, "flood").await.expect("the real Lich");
        let events = character.handle.subscribe();
        let kept = (character.handle.clone(), character.transcript.clone());
        // Its Lich runs on until the test ends.
        std::mem::forget(character);
        (kept.0, kept.1, events)
    } else {
        let (source, transcript) = AnsweringSource::logged_in(
            b"<prompt time=\"1\">&gt;</prompt>
",
        );
        let session = Session::new(source);
        let handle = session.handle();
        let events = handle.subscribe();
        tokio::spawn(session.run());
        tokio::time::sleep(Duration::from_secs(1)).await;
        (handle, transcript, events)
    };
    for n in 0..LOOKS {
        transcript.answer("look", answer(n).as_bytes());
    }
    // The window's sender: one line after another, as `Seat` sends them.
    let (typed, mut lines) = tokio::sync::mpsc::unbounded_channel::<&str>();
    let sender = handle.clone();
    tokio::spawn(async move {
        while let Some(line) = lines.recv().await {
            sender.send_typed(line).await;
        }
    });
    let start = std::time::Instant::now();
    for _ in 0..LOOKS {
        typed.send("look").unwrap();
        tokio::time::sleep(Duration::from_millis(33)).await;
    }
    let released = std::time::Instant::now();
    let last = format!("Look number {}.", LOOKS - 1);
    let through_lich = lich.is_some();
    tokio::time::timeout(Duration::from_mins(1), async {
        loop {
            match events.recv().await {
                Ok(Event::LichShown { frame, .. }) if through_lich => {
                    if let Frame::Text(text) = *frame
                        && text.content.contains(&last)
                    {
                        return;
                    }
                }
                Ok(Event::Frame(frame)) if !through_lich => {
                    if let Frame::Text(text) = *frame
                        && text.content.contains(&last)
                    {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
                _ => {}
            }
        }
    })
    .await
    .expect("the last room shown");
    println!(
        "{} looks over {:?}: the last shown {:?} after the last key ({})",
        LOOKS,
        released - start,
        released.elapsed(),
        if through_lich {
            "through Lich"
        } else {
            "Hydra alone"
        }
    );
}
