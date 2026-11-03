//! A running session feeds the player log: real bytes
//! through a real session actor, and what reaches the sink, so what is
//! tested is the **wiring** and the routing rule -- the writer's own
//! behaviour is `player_log_writer.rs`.

use std::time::Duration;

use hydra_net::{AnsweringSource, ReplaySource};
use hydra_session::player_log::{Capture, LogSink};
use hydra_session::{Origin, PlayerLog, Session};

/// Everything queued, as `(tag, text)`.
/// Each line logged, as its stream and its words: the blank lines a line
/// carries in front of its text are not its words.
fn drain(sink: &mut LogSink) -> Vec<(String, String)> {
    use hydra_session::player_log::writer::blanks_before;
    std::iter::from_fn(|| sink.try_recv())
        .map(|l| (l.stream, blanks_before(&l.text).1.to_owned()))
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
async fn a_sent_command_is_logged_under_its_sender_without_its_newline() {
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
        lines.contains(&("cmd/player".to_owned(), "look".to_owned())),
        "{lines:?}"
    );
}

/// A Lich script's line is logged as Lich's; a Lich command typed for it,
/// which goes to Lich and not the game, as the player's; what is typed
/// through Lich for the game waits to be logged as it reaches the game.
/// With the commands' feed off, none is written, whoever sent it.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_command_is_logged_under_whoever_sent_it() {
    use hydra_session::lich::{LineFrom, Sending};
    for (capture, logged) in [
        (Capture::default(), true),
        (Capture::default().set("cmd", false), false),
    ] {
        let (source, _game) = AnsweringSource::logged_in(b"<prompt time=\"1\">&gt;</prompt>\n");
        let (log, mut sink) = PlayerLog::new();
        let session = Session::new(source).with_player_log(log, &capture);
        let handle = session.handle();
        let cancel = session.cancel_token();
        let task = tokio::spawn(session.run());
        let _lich = handle.lich_door().attach().expect("a Lich");
        tokio::time::sleep(Duration::from_secs(1)).await;
        let door = handle.lich_door();
        assert_eq!(door.send("stand", LineFrom::Lich).await, Sending::Sent);
        let _ = handle.send_as_typed(";bigshot").await;
        let _ = handle.send_as_typed("look").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        cancel.cancel();
        let _ = task.await;
        let commands: Vec<(String, String)> = drain(&mut sink)
            .into_iter()
            .filter(|(tag, _)| tag.starts_with("cmd"))
            .collect();
        if logged {
            assert_eq!(
                commands,
                owned(&[("cmd/lich", "stand"), ("cmd/player", ";bigshot")]),
                "look, typed through Lich, is Lich's to send on"
            );
        } else {
            assert!(commands.is_empty(), "{commands:?}");
        }
    }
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

/// The stream rules sort what is written: a line a rule matches is tagged
/// with its stream after the one the game sent it to, before the rule built
/// in; a rule set while the session runs sorts from the next prompt.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_stream_rules_sort_what_is_written() {
    use hydra_session::stream_rules::{Rule, Rules, StreamRules};
    let exchange = include_str!("../../hydra-protocol/tests/fixtures/combat_exchange.xml");
    let wire = format!(
        "A warg howls in the distance.
{exchange}
You glance around.
         <prompt time=\"1788293799\">&gt;</prompt>
"
    );
    let mut rules = Rules::default();
    rules.rules.insert(
        0,
        Rule {
            text: Some("howls|glance".to_owned()),
            from: Some("main".to_owned()),
            ..Rule {
                name: "Flavour".to_owned(),
                to: "ambients".to_owned(),
                ..Rule::fighting()
            }
        },
    );
    rules.rules[0].fighting = false;
    rules.rules[0].copy = false;
    let (shared, problems) = StreamRules::new(&Rules::default());
    assert!(problems.is_empty());
    let (log, mut sink) = PlayerLog::new();
    // Set after the session is built: what it sorts by is the same rules.
    let session = Session::new(ReplaySource::from_bytes(wire.as_bytes()))
        .with_player_log(log, &Capture::default())
        .with_stream_rules(shared.clone());
    assert!(shared.set(&rules).is_empty());
    let _ = Box::pin(session.run()).await;
    let lines = drain(&mut sink);
    let tag = |starts: &str| {
        lines
            .iter()
            .find(|(tag, text)| tag != "brief/left_over" && text.starts_with(starts))
            .map(|(tag, _)| tag.clone())
    };
    assert_eq!(tag("A warg howls").as_deref(), Some("main/ambients"));
    assert_eq!(tag("You take aim and fire").as_deref(), Some("main/combat"));
    assert_eq!(tag("You glance around.").as_deref(), Some("main/ambients"));
}

/// The windows are told what the stream rules sorted at each prompt, the
/// player log kept or not: each line with the stream the game sent it to,
/// where it goes, and whether it stays where it was too.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_windows_are_told_what_the_rules_sorted() {
    use hydra_session::Event;
    use hydra_session::stream_rules::{Rule, Rules, SortedLine, StreamRules};
    let rules = Rules {
        loot_given: true,
        rules: vec![Rule {
            name: "Flavour".to_owned(),
            text: Some("howls".to_owned()),
            from: Some("main".to_owned()),
            fighting: false,
            copy: false,
            to: "ambients".to_owned(),
            ..Rule::fighting()
        }],
    };
    let (shared, _) = StreamRules::new(&rules);
    let wire = "A warg howls in the distance.
You see a rock.
<prompt time=\"1\">&gt;</prompt>
";
    let session = Session::new(ReplaySource::from_bytes(wire.as_bytes())).with_stream_rules(shared);
    let mut events = session.handle().subscribe();
    let _ = Box::pin(session.run()).await;
    let mut sorted = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Sorted(lines) = event {
            sorted.extend(lines);
        }
    }
    assert_eq!(
        sorted,
        [SortedLine {
            stream: "main".to_owned(),
            text: "A warg howls in the distance.".to_owned(),
            to: "ambients".to_owned(),
            copy: false,
            kept: false,
        }]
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

/// The windows are told what the lookout found new at each prompt: a line
/// it has not learned, and never a room's description; and a session with
/// a data folder keeps the lookout's choices there.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_windows_are_told_what_the_lookout_found_new() {
    use hydra_session::Event;
    let dir = std::env::temp_dir().join(format!("hydra-lookout-wiring-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // No quiet minute after the login: the test's lines come at once.
    std::fs::write(dir.join("lookout.toml"), "quiet_secs = 0\n").unwrap();
    let wire = "<app char=\"Tester\" game=\"wiring\"/>
<prompt time=\"1\">&gt;</prompt>
<style id=\"roomDesc\"/>A quiet glade, ringed with oaks.<style id=\"\"/>
A hooded figure asks, \"Are you there, Tester?\"
Obvious paths: north
<prompt time=\"2\">&gt;</prompt>
";
    let session = Session::new(ReplaySource::from_bytes(wire.as_bytes())).with_store(dir.clone());
    let mut events = session.handle().subscribe();
    let _ = Box::pin(session.run()).await;
    let mut noticed = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let Event::Lookout { lines, mark } = event {
            assert!(!mark);
            noticed.extend(lines.into_iter().map(|line| line.text));
        }
    }
    assert_eq!(
        noticed,
        ["A hooded figure asks, \"Are you there, Tester?\""]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A blank line the game sends is not logged as a line of its own: the
/// next line with words on its stream carries it in front of its text,
/// its links moved past the marks; the newline that ends a line is no
/// blank.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_blank_line_is_carried_by_the_next_line_with_words() {
    use hydra_session::player_log::writer;
    let lines = linked("first\n\n\nsecond\n\n<d>east</d>\n").await;
    let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "first",
            &writer::with_blanks(2, "second"),
            &writer::with_blanks(1, "east")
        ]
    );
    let east = &lines[2];
    assert_eq!(
        (east.links[0].from, east.links[0].to),
        (writer::BLANK.len(), writer::BLANK.len() + 4)
    );
}
