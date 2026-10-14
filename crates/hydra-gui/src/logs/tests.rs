//! The log window: what it reads, what it shows, and what it asks.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_session::player_log::reader::{Entry, Found, Streams};
use hydra_session::player_log::writer;

use super::view::Filtered;
use super::{Ask, Logs, Preset, Reply, run};

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hydra-gui-logs-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Write Nisugi's file for `key` with these `(tag, text)` lines.
fn file(root: &Path, key: &str, lines: &[(&str, &str)]) -> std::io::Result<()> {
    let path = writer::day_path(root, "Nisugi", key);
    std::fs::create_dir_all(path.parent().unwrap_or(root))?;
    let mut body = String::new();
    for (tag, text) in lines {
        body.push_str("[19:07:05.000][");
        body.push_str(tag);
        body.push_str("] ");
        body.push_str(text);
        body.push('\n');
    }
    std::fs::write(path, body)
}

fn entry(tag: &str, text: &str) -> Entry {
    Entry {
        day: "2026-09-20".to_owned(),
        at: "19:07:05.000".to_owned(),
        stream: tag.to_owned(),
        text: text.to_owned(),
        links: Vec::new(),
    }
}

#[test]
fn a_line_is_shown_by_its_class_and_dedup_folds_a_run() {
    let lines = [
        entry("main", "R>"),
        entry("main", "R>"),
        entry("main/combat", "You bull-rush an ice archon."),
        entry("spells", "Piranha (82 roisaen)"),
    ];
    let ticked: BTreeMap<String, bool> = [("combat".to_owned(), false)].into();

    let mut sifted = Filtered::default();
    let plain = sifted.of(&lines, 0, &ticked, false);
    assert_eq!(
        plain.len(),
        3,
        "combat unticked; main and spells, unheard of, shown"
    );

    let mut sifted = Filtered::default();
    let folded = sifted.of(&lines, 0, &BTreeMap::new(), true);
    assert_eq!(folded.len(), 3);
    let first = folded.get(0).expect("a line");
    assert_eq!((first.0.text.as_str(), first.1), ("R>", 2));
}

/// The rows are kept while the lines and the filters stay, and sifted
/// again when either changes.
#[test]
fn the_rows_are_sifted_again_only_when_something_changed() {
    let day = [entry("main", "one"), entry("main/combat", "two")];
    let other = [entry("main", "three")];
    let mut rows = Filtered::default();
    let all = BTreeMap::new();
    assert_eq!(rows.of(&day, 1, &all, false).len(), 2);
    let no_combat: BTreeMap<String, bool> = [("combat".to_owned(), false)].into();
    assert_eq!(
        rows.of(&day, 1, &no_combat, false).len(),
        1,
        "a filter changed"
    );
    assert_eq!(
        rows.of(&other, 2, &no_combat, false).len(),
        1,
        "the lines changed"
    );
    assert_eq!(
        rows.of(&other, 2, &no_combat, false)
            .get(0)
            .expect("a line")
            .0
            .text,
        "three"
    );
}

#[test]
fn presets_tick_the_classes_they_name() {
    assert!(Preset::Combat.ticks("combat") && !Preset::Combat.ticks("main"));
    assert!(Preset::Social.ticks("thoughts") && !Preset::Social.ticks("combat"));
    assert!(Preset::Quiet.ticks("main") && !Preset::Quiet.ticks("combat"));
    assert!(!Preset::Quiet.ticks("atmospherics"));
    assert!(Preset::Everything.ticks("anything"));
}

#[test]
fn the_reads_answer_from_the_log_on_disk() {
    let root = temp_dir("run");
    file(
        &root,
        "2026-09-20",
        &[
            ("main", "You feel fully rested."),
            ("main/combat", "You bull-rush an ice archon."),
        ],
    )
    .expect("write");

    let Reply::Days(Ok((days, usage))) = run(&root, "Nisugi", Ask::Days) else {
        panic!("days");
    };
    assert_eq!(days.len(), 1);
    assert!(days[0].1.is_some(), "a plain day has a size");
    assert_eq!(usage.days, 1);

    let Reply::Day(_, Ok(lines)) = run(&root, "Nisugi", Ask::Day("2026-09-20".to_owned())) else {
        panic!("a day");
    };
    assert_eq!(lines.len(), 2);

    let Reply::Found(_, Ok(found)) = run(&root, "Nisugi", Ask::Search("ARCHON".to_owned(), false))
    else {
        panic!("a search");
    };
    assert_eq!(found.entries.len(), 1);
    assert!(matches!(
        run(&root, "Nisugi", Ask::Search("(".to_owned(), true)),
        Reply::Found(_, Err(_))
    ));

    // An export of the window's ticks: `main` by class is the story without
    // its combat.
    let Reply::Exported(Ok(done)) = run(
        &root,
        "Nisugi",
        Ask::Export(
            "2026-09-20".to_owned(),
            "2026-09-20".to_owned(),
            Streams::classes(["main"]),
        ),
    ) else {
        panic!("an export");
    };
    assert_eq!(done.lines, 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_window_asks_for_its_days_then_the_newest_day() {
    let mut logs = Logs::new("Nisugi");
    assert_eq!(logs.take_asks(), [Ask::Days]);
    logs.answer(Reply::Days(Ok((
        vec![
            ("2026-09-21".to_owned(), Some(2048)),
            ("2026-09-20".to_owned(), None),
        ],
        hydra_session::player_log::archive::Usage::default(),
    ))));
    assert_eq!(logs.take_asks(), [Ask::Day("2026-09-21".to_owned())]);
    // The picker says each day's size, or that it is archived.
    assert_eq!(logs.day_label("2026-09-21"), "2026-09-21 · 2 KB");
    assert_eq!(logs.day_label("2026-09-20"), "2026-09-20 · archived");
    assert_eq!(
        (logs.from.as_str(), logs.to.as_str()),
        ("2026-09-21", "2026-09-21")
    );

    logs.answer(Reply::Day(
        "2026-09-21".to_owned(),
        Ok(vec![entry("main", "hello"), entry("main/combat", "swing")]),
    ));
    assert_eq!(logs.lines.len(), 2);
    assert_eq!(logs.ticked.keys().collect::<Vec<_>>(), ["combat", "main"]);
    // The answer for a day no longer chosen is dropped.
    logs.answer(Reply::Day(
        "2026-09-20".to_owned(),
        Ok(vec![entry("main", "stale")]),
    ));
    assert_eq!(logs.lines.len(), 2);

    logs.preset(Preset::Combat);
    assert_eq!(logs.export_streams(), Streams::classes(["combat"]));
    logs.preset(Preset::Everything);
    assert_eq!(logs.export_streams(), Streams::all());
}

#[test]
fn the_window_draws_a_day_and_a_preset_hides_what_it_does_not_tick() {
    let mut logs = Logs::new("Nisugi");
    // Answered through the inbox, as a read answers: taking a reply is what
    // counts it as no longer waiting, which stops the spinner.
    let inbox = logs.inbox();
    let _ = logs.take_asks();
    crate::logs::lock(&inbox).push(Reply::Days(Ok((
        vec![("2026-09-20".to_owned(), Some(9850 * 1024))],
        hydra_session::player_log::archive::Usage::default(),
    ))));
    logs.take_replies();
    let _ = logs.take_asks();
    crate::logs::lock(&inbox).push(Reply::Day(
        "2026-09-20".to_owned(),
        Ok(vec![
            entry("main", "You feel fully rested."),
            entry("main/combat", "You bull-rush an ice archon."),
        ]),
    ));
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), logs);
    harness.run();
    for label in [
        "Recent",
        "You feel fully rested.",
        "You bull-rush an ice archon.",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    harness.get_by_label("Combat").click();
    harness.run();
    assert!(harness.query_by_label("You feel fully rested.").is_none());
    assert!(
        harness
            .query_by_label("You bull-rush an ice archon.")
            .is_some()
    );
}

/// Two searches run at once: the first, slower, answering last does not
/// put its lines under the second's words.
#[test]
fn an_older_search_answering_late_is_not_shown() {
    let mut logs = Logs::new("Nisugi");
    logs.ask_search("archon", false);
    logs.ask_search("kobold", false);
    let found = |text: &str| Found {
        entries: vec![entry("main", text)],
        more: false,
    };
    logs.answer(Reply::Found(
        ("kobold".to_owned(), false),
        Ok(found("A kobold growls.")),
    ));
    logs.answer(Reply::Found(
        ("archon".to_owned(), false),
        Ok(found("The archon falls.")),
    ));
    let shown = logs
        .found
        .as_ref()
        .map(|found| found.entries[0].text.clone());
    assert_eq!(shown.as_deref(), Some("A kobold growls."));
}

/// Lines the log could not keep up with are said, so a day read back is
/// not taken for whole.
#[test]
fn lines_the_log_dropped_are_said() {
    let mut logs = Logs::new("Nisugi");
    logs.dropped = 12;
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), logs);
    harness.run();
    assert!(
        harness
            .query_by_label_contains("12 lines this session")
            .is_some()
    );
}

/// A logged line's links are drawn as the story's are, and one clicked is
/// kept for the character's play window to do.
#[test]
fn a_link_in_a_logged_line_is_clicked_for_the_play_window() {
    use hydra_session::player_log::{Does, LogLink};
    let mut logs = Logs::new("Nisugi");
    let inbox = logs.inbox();
    let _ = logs.take_asks();
    crate::logs::lock(&inbox).push(Reply::Days(Ok((
        vec![("2026-09-20".to_owned(), Some(1024))],
        hydra_session::player_log::archive::Usage::default(),
    ))));
    logs.take_replies();
    let _ = logs.take_asks();
    let mut archon = entry("main", "You see an ice archon.");
    archon.links.push(LogLink {
        from: 8,
        to: 21,
        does: Does::Object {
            exist: "77".to_owned(),
            noun: "archon".to_owned(),
            coord: None,
        },
    });
    let mut east = entry("main", "east");
    east.links.push(LogLink {
        from: 0,
        to: 4,
        does: Does::Command {
            command: "east".to_owned(),
        },
    });
    crate::logs::lock(&inbox).push(Reply::Day("2026-09-20".to_owned(), Ok(vec![archon, east])));
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), logs);
    harness.run();
    assert!(harness.query_by_label("You see an ice archon.").is_some());
    harness.get_by_label("east").click();
    harness.run();
    assert_eq!(
        harness.state_mut().take_clicks(),
        [hydra_ui::RunLink::Command {
            command: "east".to_owned()
        }]
    );
}

/// Closed, a window asks for nothing: a day read while it is closed would
/// wait in its inbox, unseen, as big as the day. Opened again, it asks for
/// its days and the day it showed.
#[test]
fn a_closed_window_reads_nothing_until_it_opens_again() {
    let mut logs = Logs::new("Nisugi");
    let _ = logs.take_asks();
    logs.answer(Reply::Days(Ok((
        vec![("2026-09-21".to_owned(), Some(2048))],
        hydra_session::player_log::archive::Usage::default(),
    ))));
    assert_eq!(logs.take_asks(), [Ask::Day("2026-09-21".to_owned())]);
    logs.answer(Reply::Day(
        "2026-09-21".to_owned(),
        Ok(vec![Entry {
            day: "2026-09-21".to_owned(),
            at: "12:00:00.000".to_owned(),
            stream: "main".to_owned(),
            text: "A kobold arrives.".to_owned(),
            links: Vec::new(),
        }]),
    ));
    assert_eq!(logs.lines.len(), 1);
    logs.close();
    assert!(!logs.open);
    assert!(logs.lines.is_empty(), "the day let go");
    assert_eq!(logs.take_asks(), [], "nothing read while closed");
    logs.reopen();
    assert!(logs.open);
    assert_eq!(
        logs.take_asks(),
        [Ask::Days, Ask::Day("2026-09-21".to_owned())]
    );
    logs.reopen();
    assert_eq!(logs.take_asks(), [], "open already: asked once");
}
