//! The walk over a stand-in game: two rooms, every exit tried once each
//! way, the verbs asked once per room, the log written, and a resume
//! that picks the run up where it stopped.
//!
//! No test here reaches a live service: the game is an `AnsweringSource`,
//! and time is paused.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hydra_net::{AnsweringSource, TranscriptHandle};
use hydra_session::Session;
use hydra_survey::log::{Body, EdgeResult, Happening, read};
use hydra_survey::{Progress, Resume, Setting, survey};
use tokio_util::sync::CancellationToken;

const PROMPT: &[u8] = b"<prompt time=\"100\">&gt;</prompt>\n";

/// A room arrival as the wire sends it.
fn room(uid: &str, title: &str, desc: &str, paths: &str, dirs: &[&str], objs: &str) -> Vec<u8> {
    let mut compass = String::new();
    for d in dirs {
        compass.push_str("<dir value=\"");
        compass.push_str(d);
        compass.push_str("\"/>");
    }
    format!(
        "<nav rm='{uid}'/><streamWindow id='room' title='Room' subtitle=\" - {title}\" location='center' target='drop' ifClosed='' resident='true'/><clearStream id='room'/><pushStream id='room'/><compDef id='room desc'>{desc}</compDef><compDef id='room objs'>{objs}</compDef>\n<compDef id='room exits'>Obvious paths: {paths}</compDef>\n<roommeta weather=\"0\" inside=\"0\" nearby=\"7\"/>\n<popStream/>\n<compass>{compass}</compass><prompt time=\"100\">&gt;</prompt>\n"
    )
    .into_bytes()
}

fn line(text: &str) -> Vec<u8> {
    format!("{text}\n<prompt time=\"100\">&gt;</prompt>\n").into_bytes()
}

/// The verbs answered once for one room.
fn answer_verbs(game: &TranscriptHandle, water: bool) {
    game.answer(
        "splash",
        &line(if water {
            "You just splashed yourself!"
        } else {
            "How do you plan to do that here?"
        }),
    );
    game.answer(
        "forage sense",
        &line("You do not spot any forageables in the area."),
    );
    game.answer(
        "location",
        &line("You carefully survey your surroundings and guess that your current location is Kraken's Fall or somewhere close to it."),
    );
    game.answer(
        "anal room",
        &line("You don't see any exits leading away from the area."),
    );
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-survey-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Two rooms: the walk goes north, back south, tries the locked door and
/// stops when nothing is left, and the log says all of it.
#[tokio::test(start_paused = true)]
async fn two_rooms_are_walked_each_way_and_logged() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(&room(
        "1",
        "[Road, Start]",
        "A road.",
        "<d>north</d>",
        &["n"],
        "  You also see a <a exist=\"-1\" noun=\"door\">locked door</a> and a <a exist=\"-2\" noun=\"tree\">tree</a>.",
    ));
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;

    answer_verbs(&game, false);
    game.answer(
        "n",
        &room("2", "[Road, End]", "The end.", "<d>south</d>", &["s"], ""),
    );
    answer_verbs(&game, true);
    game.answer(
        "s",
        &room(
            "1",
            "[Road, Start]",
            "A road.",
            "<d>north</d>",
            &["n"],
            "  You also see a <a exist=\"-1\" noun=\"door\">locked door</a> and a <a exist=\"-2\" noun=\"tree\">tree</a>.",
        ),
    );
    game.answer("go door", &line("The door appears to be closed."));
    game.answer("open door", &line("It is locked."));
    game.answer("go door", &line("The door appears to be closed."));

    let dir = temp_dir("walk");
    let told: Arc<Mutex<Vec<Progress>>> = Arc::default();
    let tell = {
        let told = Arc::clone(&told);
        Arc::new(move |progress: Progress| told.lock().expect("told").push(progress))
    };
    let setting = Setting {
        dir: dir.clone(),
        server: "GST".to_owned(),
        character: "Nisugi".to_owned(),
        resume: Resume::New,
    };
    let summary = survey(handle, setting, CancellationToken::new(), tell)
        .await
        .expect("surveyed");
    assert!(summary.done, "{summary:?}");
    assert_eq!((summary.rooms, summary.edges, summary.untried), (2, 2, 0));

    let sent = game.lines();
    assert_eq!(
        sent,
        [
            "splash",
            "forage sense",
            "location",
            "anal room",
            "n",
            "splash",
            "forage sense",
            "location",
            "anal room",
            "s",
            "go door",
            "open door",
            "go door",
        ],
        "{sent:?}"
    );

    check_log(&summary.path);
    let told = told.lock().expect("told");
    assert!(matches!(&told[0], Progress::Started { resumed: false, .. }));
    assert!(
        told.iter()
            .any(|p| matches!(p, Progress::Room { sid, rooms: 2, .. } if sid == "s2"))
    );
    drop(told);
    running.abort();
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the two-room walk's log must say.
#[expect(clippy::expect_used, reason = "a test's helper")]
fn check_log(path: &std::path::Path) {
    let records = read(path).expect("read");
    let rooms: Vec<_> = records
        .iter()
        .filter_map(|record| match &record.body {
            Body::Room(room) => Some(room.as_ref().clone()),
            _ => None,
        })
        .collect();
    assert_eq!(rooms.len(), 2);
    assert_eq!(rooms[0].sid, "s1");
    assert_eq!(rooms[0].uid.as_deref(), Some("1"));
    assert_eq!(rooms[0].title, "[Road, Start]");
    assert_eq!(rooms[0].desc, "A road.");
    assert_eq!(rooms[0].paths, "Obvious paths: north");
    assert_eq!(rooms[0].compass, ["n"]);
    assert_eq!(rooms[0].exits, ["n", "go door"]);
    assert_eq!(
        rooms[0].roommeta.get("nearby").map(String::as_str),
        Some("7")
    );
    assert_eq!(rooms[0].location.as_deref(), Some("Kraken's Fall"));
    assert_eq!(rooms[0].pos, Some([0, 0, 0]));
    assert_eq!(rooms[1].sid, "s2");
    assert_eq!(
        rooms[1]
            .via
            .as_ref()
            .map(|via| (via.from.as_str(), via.cmd.as_str())),
        Some(("s1", "n"))
    );
    assert_eq!(rooms[1].pos, Some([0, -1, 0]));

    let edges: Vec<_> = records
        .iter()
        .filter_map(|record| match &record.body {
            Body::Edge(edge) => Some((
                edge.from.as_str(),
                edge.cmd.as_str(),
                edge.to.as_deref(),
                edge.result,
                edge.dir.as_deref(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        edges,
        [
            ("s1", "n", Some("s2"), EdgeResult::Arrived, Some("n")),
            ("s2", "s", Some("s1"), EdgeResult::Arrived, Some("s")),
            ("s1", "go door", None, EdgeResult::Failed, None),
        ]
    );
    let verbs = records
        .iter()
        .filter(|record| matches!(record.body, Body::Verb(_)))
        .count();
    assert_eq!(verbs, 8);
    assert!(records.iter().any(|record| matches!(
        &record.body,
        Body::Verb(verb) if verb.verb == "splash" && verb.sid == "s2" && verb.prompt_closed
            && verb.lines == ["You just splashed yourself!"]
    )));
    assert!(matches!(
        &records.last().expect("some").body,
        Body::Event(event) if event.what == Happening::Stopped
    ));
}

/// A stop ends the walk after the command under way, the log says
/// stopped, and a resume reads the rooms back and goes on with what is
/// left, without asking the verbs again.
#[tokio::test(start_paused = true)]
async fn a_stopped_run_is_resumed_from_its_log() {
    let (source, game) = AnsweringSource::logged_in(PROMPT);
    game.say(&room(
        "1",
        "[Road, Start]",
        "A road.",
        "<d>north</d>, <d>east</d>",
        &["n", "e"],
        "",
    ));
    let session = Session::new(source);
    let handle = session.handle();
    let running = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_millis(10)).await;

    answer_verbs(&game, false);
    game.answer("n", &line("You can't go there."));
    let dir = temp_dir("resume");
    let setting = Setting {
        dir: dir.clone(),
        server: "GST".to_owned(),
        character: "Nisugi".to_owned(),
        resume: Resume::New,
    };
    let stop = CancellationToken::new();
    let tell = Arc::new(|_: Progress| {});
    let first = {
        let (handle, setting, stop, tell) =
            (handle.clone(), setting.clone(), stop.clone(), tell.clone());
        tokio::spawn(async move { survey(handle, setting, stop, tell).await })
    };
    // Past the verbs and the refused north: east is written and left
    // unanswered, and the stop lands in its open ask.
    while game.lines().len() < 5 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    game.hold_replies();
    while game.lines().len() < 6 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    stop.cancel();
    let summary = first.await.expect("ran").expect("summarised");
    assert!(!summary.done);
    assert_eq!(summary.rooms, 1);
    let sent = game.lines();
    assert_eq!(sent.len(), 6, "{sent:?}");
    game.release_replies();

    game.answer(
        "e",
        &room("2", "[Road, East]", "East.", "<d>west</d>", &["w"], ""),
    );
    answer_verbs(&game, false);
    game.answer(
        "w",
        &room(
            "1",
            "[Road, Start]",
            "A road.",
            "<d>north</d>, <d>east</d>",
            &["n", "e"],
            "",
        ),
    );
    let setting = Setting {
        resume: Resume::Newest,
        ..setting
    };
    let summary = survey(handle, setting, CancellationToken::new(), tell)
        .await
        .expect("resumed");
    let sent = game.lines();
    let records = read(&summary.path).expect("read");
    assert!(
        summary.done,
        "{summary:?}
{sent:?}
{records:#?}"
    );
    assert_eq!(
        (summary.rooms, summary.edges),
        (2, 2),
        "{sent:?}
{records:#?}"
    );
    let sent = game.lines();
    assert_eq!(
        &sent[6..],
        ["e", "splash", "forage sense", "location", "anal room", "w"],
        "{sent:?}"
    );
    let records = read(&summary.path).expect("read");
    let events: Vec<Happening> = records
        .iter()
        .filter_map(|record| match &record.body {
            Body::Event(event) => Some(event.what),
            _ => None,
        })
        .collect();
    assert_eq!(
        events,
        [Happening::Stopped, Happening::Resumed, Happening::Stopped]
    );
    running.abort();
    let _ = std::fs::remove_dir_all(&dir);
}
