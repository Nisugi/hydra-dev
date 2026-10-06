//! A running session feeds the player log: real bytes
//! through a real session actor, and what reaches the sink, so what is
//! tested is the **wiring** and the routing rule -- the writer's own
//! behaviour is `player_log_writer.rs`.

use std::time::Duration;

use hydra_net::{AnsweringSource, ReplaySource};
use hydra_session::player_log::{Capture, LogSink};
use hydra_session::{Origin, PlayerLog, Session};

/// Everything queued, as `(tag, text)`.
fn drain(sink: &mut LogSink) -> Vec<(String, String)> {
    std::iter::from_fn(|| sink.try_recv())
        .map(|l| (l.stream, l.text))
        .collect()
}

async fn logged(wire: &str) -> Vec<(String, String)> {
    logged_with(wire, &Capture::default()).await
}

async fn logged_with(wire: &str, capture: &Capture) -> Vec<(String, String)> {
    let (log, mut sink) = PlayerLog::new();
    let session =
        Session::new(ReplaySource::from_bytes(wire.as_bytes())).with_player_log(log, capture);
    let _ = Box::pin(session.run()).await;
    drain(&mut sink)
}

fn owned(lines: &[(&str, &str)]) -> Vec<(String, String)> {
    lines
        .iter()
        .map(|(tag, text)| ((*tag).to_owned(), (*text).to_owned()))
        .collect()
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn main_window_text_is_logged_as_main() {
    let lines = logged("You see nothing unusual.\n").await;
    assert_eq!(lines, owned(&[("main", "You see nothing unusual.")]));
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_line_split_at_a_link_is_one_line_with_its_markup_gone() {
    // One displayed line, three frames. A completed line comes first: logging
    // on every text frame would write `before` again for each of them.
    let lines = logged("before\nYou see <a exist=\"1\" noun=\"rock\">a rock</a> here.\n").await;
    assert_eq!(
        lines,
        owned(&[("main", "before"), ("main", "You see a rock here.")])
    );
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_readout_is_off_by_default_and_a_text_stream_is_on() {
    // Every feed is available, and which are WRITTEN is
    // configurable because the readouts eat disk.
    let wire = concat!(
        "<clearStream id='inv'/><pushStream id='inv'/>Your worn items are:\n",
        "  a pebbled grey leather doublet\n<popStream/>",
        "<pushStream id='thoughts'/>[OOC] someone: hi\n<popStream/>",
        "after\n",
    );
    let lines = logged(wire).await;
    assert_eq!(
        lines,
        owned(&[("thoughts", "[OOC] someone: hi"), ("main", "after")])
    );
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_readout_switched_on_is_written_only_when_it_changes() {
    let readout = "<clearStream id='inv'/><pushStream id='inv'/>a doublet\n<popStream/>";
    let prompt = "<prompt time=\"1\">&gt;</prompt>\n";
    let wire = format!("{readout}{prompt}{readout}{prompt}");
    let lines = logged_with(&wire, &Capture::default().set("inv", true)).await;
    assert_eq!(
        lines,
        owned(&[("inv", "a doublet")]),
        "once, unchanged after"
    );
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn blank_lines_are_not_logged() {
    let lines = logged("first\n\n   \nsecond\n").await;
    assert_eq!(lines.len(), 2, "{lines:?}");
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_feed_switched_off_is_not_written() {
    let wire = "<pushStream id='thoughts'/>chatter\n<popStream/>kept\n";
    let lines = logged_with(wire, &Capture::default().set("thoughts", false)).await;
    assert_eq!(lines, owned(&[("main", "kept")]));
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_sent_command_is_logged_as_cmd_without_its_newline() {
    let (source, _game) = AnsweringSource::logged_in(b"<prompt time=\"1\">&gt;</prompt>\n");
    let (log, mut sink) = PlayerLog::new();
    let session = Session::new(source).with_player_log(log, &Capture::default());
    let handle = session.handle();
    let cancel = session.cancel_token();
    let task = tokio::spawn(session.run());
    tokio::time::sleep(Duration::from_secs(1)).await;
    let _ = handle
        .send("look", Origin::Player, Duration::from_secs(5))
        .await;
    cancel.cancel();
    let _ = task.await;
    let lines = drain(&mut sink);
    assert!(
        lines.contains(&("cmd".to_owned(), "look".to_owned())),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_chunk_the_combat_definitions_recognise_is_tagged_combat() {
    // The goal: a combat feed separable from the main feed. A REAL
    // exchange (`combat_exchange.xml`, cut from live traffic), then a chunk of
    // ordinary text, so the test tells "this chunk was combat" from
    // "everything after the first swing is combat". A thought inside the
    // combat chunk is someone else's words, and keeps its own tag.
    let exchange = include_str!("../../hydra-protocol/tests/fixtures/combat_exchange.xml");
    let wire = format!(
        "<pushStream id='thoughts'/>mid-swing chatter\n<popStream/>{exchange}\n\
         You glance around.\n<prompt time=\"1788293799\">&gt;</prompt>\n"
    );
    let lines = logged(&wire).await;
    let tag = |starts: &str| {
        lines
            .iter()
            .find(|(_, text)| text.starts_with(starts))
            .map(|(tag, _)| tag.clone())
    };
    assert_eq!(tag("mid-swing chatter").as_deref(), Some("thoughts"));
    assert_eq!(
        tag("You take aim and fire").as_deref(),
        Some("main/combat"),
        "{lines:?}"
    );
    assert_eq!(
        tag("You glance around.").as_deref(),
        Some("main"),
        "combat leaked into the next chunk"
    );
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_launch_key_is_never_written() {
    let (log, mut sink) = PlayerLog::new();
    log.redact("SECRETKEY", "[KEY]");
    let session = Session::new(ReplaySource::from_bytes(b"your key is SECRETKEY\n"))
        .with_player_log(log, &Capture::default());
    let _ = Box::pin(session.run()).await;
    // The channel carries the line as the game said it; the writer strips
    // it on the way to disk.
    let line = sink.try_recv().expect("a line");
    let dir = std::env::temp_dir().join(format!("hydra-log-key-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (relay, relay_sink) = PlayerLog::new();
    relay.redact("SECRETKEY", "[KEY]");
    relay.record(line);
    drop(relay);
    let writer = hydra_session::player_log::writer::PlayerWriter::new(&dir, "Ashryn");
    writer.run(relay_sink).await;
    let days = hydra_session::player_log::writer::days(&dir, "Ashryn").expect("days");
    let text = std::fs::read_to_string(&days[0]).expect("the day's file");
    assert!(text.contains("your key is [KEY]"), "{text}");
    assert!(!text.contains("SECRETKEY"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a session's lines were logged with: text and links.
async fn linked(wire: &str) -> Vec<hydra_session::player_log::LogLine> {
    let (log, mut sink) = PlayerLog::new();
    let session = Session::new(ReplaySource::from_bytes(wire.as_bytes()))
        .with_player_log(log, &Capture::default());
    let _ = Box::pin(session.run()).await;
    std::iter::from_fn(|| sink.try_recv()).collect()
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_lines_links_are_logged_where_they_sit_and_a_one_time_one_is_not() {
    use hydra_session::player_log::{Does, LogLink};
    let lines = linked(concat!(
        "You see <a exist=\"1\" noun=\"rock\">a <pushBold/>rock<popBold/></a> and <d>east</d>.\n",
        "Ways:\n<d cmd='go door'>door</d>\n",
        "Your goals: <a href='/gs4/play/cm/loader.asp?hmac=x'>here</a>.\n",
    ))
    .await;
    let rock = &lines[0];
    assert_eq!(rock.text, "You see a rock and east.");
    assert_eq!(
        rock.links,
        [
            LogLink {
                from: 8,
                to: 14,
                does: Does::Object {
                    exist: "1".to_owned(),
                    noun: "rock".to_owned(),
                    coord: None,
                },
            },
            LogLink {
                from: 19,
                to: 23,
                does: Does::Command {
                    command: "east".to_owned(),
                },
            },
        ]
    );
    // A line of its own after a newline keeps its own link.
    let door = lines.iter().find(|line| line.text == "door").unwrap();
    assert_eq!((door.links[0].from, door.links[0].to), (0, 4));
    // The skill manager's one-time link is left out; its text is kept.
    let goals = lines
        .iter()
        .find(|line| line.text.starts_with("Your goals"))
        .unwrap();
    assert!(goals.links.is_empty());
}
