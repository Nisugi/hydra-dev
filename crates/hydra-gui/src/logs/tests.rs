//! The log window: what it reads, what it shows, and what it asks.

use std::path::{Path, PathBuf};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_session::player_log::reader::{Entry, Page, Parts, Resume, Streams, Tail};
use hydra_session::player_log::writer;

use super::read::{Hit, Search};
use super::view::{Filtered, View};
use super::{Ask, Logs, Preset, Remembered, Reply, Show, run};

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

/// A view with these classes ticked or not, folding runs when `dedup`.
fn ticking(ticked: &[(&str, bool)], dedup: bool) -> View {
    View {
        ticked: ticked
            .iter()
            .map(|(class, on)| ((*class).to_owned(), *on))
            .collect(),
        dedup,
        ..View::default()
    }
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
    let mut sifted = Filtered::default();
    let plain = sifted.of(&lines, 0, &ticking(&[("combat", false)], false), None);
    assert_eq!(
        plain.len(),
        3,
        "combat unticked; main and spells, unheard of, shown"
    );

    let mut sifted = Filtered::default();
    let folded = sifted.of(&lines, 0, &ticking(&[], true), None);
    assert_eq!(folded.len(), 3);
    let first = folded.get(0).expect("a line");
    assert_eq!((first.0.text.as_str(), first.1), ("R>", 2));
}

/// A command is of the commands' class whoever sent it, a log written
/// before senders were kept included; its sender is its own.
#[test]
fn a_command_is_a_command_whoever_sent_it() {
    use hydra_session::player_log::sender;
    for tag in ["cmd", "cmd/player", "cmd/lich", "cmd/travel"] {
        assert_eq!(super::view::class(tag), "cmd", "{tag}");
    }
    assert_eq!(super::view::class("main/combat"), "combat");
    assert_eq!(sender("cmd/lich"), Some("lich"));
    assert_eq!(sender("cmd"), None, "before senders were kept");
    assert_eq!(sender("main"), None);
}

/// The rows are kept while the lines and the filters stay, and sifted
/// again when either changes.
#[test]
fn the_rows_are_sifted_again_only_when_something_changed() {
    let day = [entry("main", "one"), entry("main/combat", "two")];
    let other = [entry("main", "three")];
    let mut rows = Filtered::default();
    let all = View::default();
    assert_eq!(rows.of(&day, 1, &all, None).len(), 2);
    let no_combat = ticking(&[("combat", false)], false);
    assert_eq!(
        rows.of(&day, 1, &no_combat, None).len(),
        1,
        "a filter changed"
    );
    assert_eq!(
        rows.of(&other, 2, &no_combat, None).len(),
        1,
        "the lines changed"
    );
    assert_eq!(
        rows.of(&other, 2, &no_combat, None)
            .get(0)
            .expect("a line")
            .0
            .text,
        "three"
    );
}

/// A command from a sender not ticked is not shown, and not exported; a
/// command logged before senders were kept, and every other line, are.
#[test]
fn a_sender_not_ticked_hides_its_commands() {
    let lines = [
        entry("cmd/player", "look"),
        entry("cmd/lich", "stand"),
        entry("cmd", "north"),
        entry("main", "You stand up."),
    ];
    let mut view = View::default();
    view.learn(&lines);
    assert_eq!(
        view.senders.keys().collect::<Vec<_>>(),
        ["lich", "player"],
        "the senders seen, each ticked"
    );
    view.senders.insert("lich".to_owned(), false);
    let mut sifted = Filtered::default();
    let shown = sifted.of(&lines, 0, &view, None);
    let texts: Vec<&str> = (0..shown.len())
        .filter_map(|row| shown.get(row))
        .map(|(entry, _)| entry.text.as_str())
        .collect();
    assert_eq!(texts, ["look", "north", "You stand up."]);
    assert_eq!(
        view.export_streams(),
        Streams::all().without_senders(["lich"])
    );
}

/// A class first seen is ticked as the preset last chosen says, and
/// ticked when none was.
#[test]
fn a_class_first_seen_is_ticked_as_the_preset_says() {
    let mut view = View::default();
    view.learn(&[entry("main", "hello")]);
    assert_eq!(view.ticked.get("main"), Some(&true), "no preset: ticked");
    view.preset(Preset::Combat);
    assert_eq!(view.ticked.get("main"), Some(&false));
    view.learn(&[
        entry("thoughts", "[General]-GSIV:Nisugi: \"hi\""),
        entry("main/combat", "You swing."),
    ]);
    assert_eq!(view.ticked.get("thoughts"), Some(&false));
    assert_eq!(view.ticked.get("combat"), Some(&true));
    // A box ticked by hand stays as it was.
    view.ticked.insert("thoughts".to_owned(), true);
    view.learn(&[entry("thoughts", "again")]);
    assert_eq!(view.ticked.get("thoughts"), Some(&true));
}

#[test]
fn presets_tick_the_classes_they_name() {
    assert!(Preset::Combat.ticks("combat") && !Preset::Combat.ticks("main"));
    assert!(Preset::Social.ticks("thoughts") && !Preset::Social.ticks("combat"));
    assert!(Preset::Quiet.ticks("main") && !Preset::Quiet.ticks("combat"));
    assert!(!Preset::Quiet.ticks("atmospherics"));
    assert!(Preset::Everything.ticks("anything"));
    assert!(Preset::Commands.ticks("cmd") && !Preset::Commands.ticks("main"));
    assert!(!Preset::Commands.ticks("hydra"));
}

#[test]
fn the_reads_answer_from_the_log_on_disk() {
    let root = temp_dir("run");
    let rules = hydra_session::stream_rules::StreamRules::default().current();
    file(
        &root,
        "2026-09-20",
        &[
            ("main", "You feel fully rested."),
            ("main/combat", "You bull-rush an ice archon."),
        ],
    )
    .expect("write");

    let Reply::Days(Ok((days, usage))) = run(&root, ("Nisugi", &rules), Ask::Days) else {
        panic!("days");
    };
    assert_eq!(days.len(), 1);
    assert!(days[0].1.is_some(), "a plain day has a size");
    assert_eq!(usage.days, 1);

    let Reply::Day(_, Ok((lines, _))) =
        run(&root, ("Nisugi", &rules), Ask::Day("2026-09-20".to_owned()))
    else {
        panic!("a day");
    };
    assert_eq!(lines.len(), 2);

    let search = |query: &str, regex: bool| Search {
        query: query.to_owned(),
        regex,
        days: ("2026-09-20".to_owned(), "2026-09-20".to_owned()),
        streams: Streams::all(),
    };
    let Reply::Found(_, false, Ok(found)) = run(
        &root,
        ("Nisugi", &rules),
        Ask::Search(search("ARCHON", false), None),
    ) else {
        panic!("a search");
    };
    assert_eq!(found.entries.len(), 1);
    assert!(matches!(
        run(
            &root,
            ("Nisugi", &rules),
            Ask::Search(search("(", true), None)
        ),
        Reply::Found(_, _, Err(_))
    ));
    // The lines around one.
    let hit = Hit::of(&found.entries[0]);
    let Reply::Around(_, Ok(Some((around, at)))) =
        run(&root, ("Nisugi", &rules), Ask::Around(hit, 5))
    else {
        panic!("the lines around it");
    };
    assert_eq!((around.len(), at), (2, 1));

    // An export of the window's ticks: `main` by class is the story without
    // its combat.
    let Reply::Exported(Ok(done)) = run(
        &root,
        ("Nisugi", &rules),
        Ask::Export(
            "2026-09-20".to_owned(),
            "2026-09-20".to_owned(),
            Streams::classes(["main"]),
            Parts::default(),
        ),
    ) else {
        panic!("an export");
    };
    assert_eq!(done.lines, 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_window_asks_for_its_days_then_the_newest_day() {
    let mut logs = Logs::new("Nisugi", View::default());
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

    logs.answer(day_read(
        "2026-09-21",
        vec![entry("main", "hello"), entry("main/combat", "swing")],
    ));
    assert_eq!(logs.lines.len(), 2);
    assert_eq!(
        logs.view.ticked.keys().collect::<Vec<_>>(),
        ["combat", "main"]
    );
    // The answer for a day no longer chosen is dropped.
    logs.answer(day_read("2026-09-20", vec![entry("main", "stale")]));
    assert_eq!(logs.lines.len(), 2);

    logs.view.preset(Preset::Combat);
    assert_eq!(logs.view.export_streams(), Streams::classes(["combat"]));
    logs.view.preset(Preset::Everything);
    assert_eq!(logs.view.export_streams(), Streams::all());
}

#[test]
fn the_window_draws_a_day_and_a_preset_hides_what_it_does_not_tick() {
    let mut logs = Logs::new("Nisugi", View::default());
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
    crate::logs::lock(&inbox).push(day_read(
        "2026-09-20",
        vec![
            entry("main", "You feel fully rested."),
            entry("main/combat", "You bull-rush an ice archon."),
        ],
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

/// The window's day, as a read answers it: `lines` on 2026-09-20.
fn showing(lines: Vec<Entry>, view: View) -> Logs {
    let mut logs = Logs::new("Nisugi", view);
    let inbox = logs.inbox();
    let _ = logs.take_asks();
    crate::logs::lock(&inbox).push(Reply::Days(Ok((
        vec![("2026-09-20".to_owned(), Some(1024))],
        hydra_session::player_log::archive::Usage::default(),
    ))));
    logs.take_replies();
    let _ = logs.take_asks();
    crate::logs::lock(&inbox).push(day_read("2026-09-20", lines));
    logs
}

/// *Show* leaves out the parts of a line turned off: its time, its class,
/// a command's sender; with links off, a link is plain text, nothing to
/// click.
#[test]
fn show_leaves_out_the_parts_of_a_line_turned_off() {
    use hydra_session::player_log::{Does, LogLink};
    let mut east = entry("main", "east");
    east.links.push(LogLink {
        from: 0,
        to: 4,
        does: Does::Command {
            command: "east".to_owned(),
        },
    });
    let lines = vec![entry("cmd/lich", "stand"), east];
    let drawn = |show: Show| {
        let view = View {
            show,
            ..View::default()
        };
        let mut harness = Harness::builder()
            .with_size((1000.0, 640.0))
            .build_ui_state(
                |ui, logs: &mut Logs| logs.show(ui),
                showing(lines.clone(), view),
            );
        harness.run();
        harness
    };
    // `cmd` and `lich` are boxes to tick as well as parts of the line.
    // Both lines were written at 19:07:05.
    let harness = drawn(Show::default());
    assert_eq!(harness.query_all_by_label("19:07:05").count(), 2);
    for label in ["cmd", "lich"] {
        assert_eq!(harness.query_all_by_label(label).count(), 2, "{label}");
    }
    for label in ["stand", "east"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    let mut harness = drawn(Show {
        time: false,
        class: false,
        highlights: false,
        sender: false,
        links: false,
    });
    assert_eq!(harness.query_all_by_label("19:07:05").count(), 0);
    for label in ["cmd", "lich"] {
        assert_eq!(
            harness.query_all_by_label(label).count(),
            1,
            "{label} left out of the line"
        );
    }
    harness.get_by_label("east").click();
    harness.run();
    assert_eq!(harness.state_mut().take_clicks(), [], "plain text");
}

/// What a window shows is kept when it changes, and the next window, in
/// this run or the next, opens on it.
#[test]
fn what_a_window_shows_is_kept_for_the_next() {
    let data = temp_dir("remembered");
    std::fs::create_dir_all(&data).expect("the folder");
    let mut kept = Remembered::load(&data);
    assert_eq!(*kept.view(), View::default(), "no file: the first view");
    let mut logs = Logs::new("Nisugi", kept.view().clone());
    assert_eq!(logs.take_changed_view(), None);
    logs.view.preset(Preset::Commands);
    logs.view.show.time = false;
    let changed = logs.take_changed_view().expect("changed");
    assert_eq!(logs.take_changed_view(), None, "told once");
    kept.keep(&changed);
    assert_eq!(kept.finish(), None);
    let again = Remembered::load(&data);
    assert_eq!(again.view().preset, Some(Preset::Commands));
    assert!(!again.view().show.time);
    let _ = std::fs::remove_dir_all(&data);
}

/// Ctrl+F opens Find over the day's lines: what is typed is found among
/// the lines shown, whatever its case, the latest first; F3 goes to the
/// one found before, Shift+F3 after; a line the filters leave out is
/// counted, never gone to; Escape closes the bar. In *Search*, Ctrl+F takes
/// the keyboard to the search's field.
#[test]
fn find_goes_through_the_lines_shown() {
    use egui::accesskit::Role;
    let lines = vec![
        entry("main", "An ice archon arrives."),
        entry("main", "You see a rock."),
        entry("main/combat", "The ARCHON falls."),
        entry("main", "Another archon arrives."),
    ];
    let view = ticking(&[("combat", false)], false);
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), showing(lines, view));
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    harness.run();
    let field = (Role::TextInput, "Find");
    assert!(
        harness.get_by_role_and_label(field.0, field.1).is_focused(),
        "open, the keyboard taken to it"
    );
    harness
        .get_by_role_and_label(field.0, field.1)
        .type_text("archon");
    harness.run();
    assert!(
        harness.query_by_label("1 of 2").is_some(),
        "the latest first"
    );
    assert!(harness.query_by_label("1 more not shown").is_some());
    harness.key_press(egui::Key::F3);
    harness.run();
    assert!(harness.query_by_label("2 of 2").is_some());
    harness.key_press(egui::Key::F3);
    harness.run();
    assert!(
        harness.query_by_label("2 of 2").is_some(),
        "none older than the oldest shown"
    );
    harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F3);
    harness.run();
    assert!(harness.query_by_label("1 of 2").is_some());
    harness.get_by_role_and_label(field.0, field.1).focus();
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(
        harness.query_by_role_and_label(field.0, field.1).is_none(),
        "closed"
    );
    harness.get_by_label("Search").click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    harness.run();
    assert!(harness.get_by_role(Role::TextInput).is_focused());
}

/// Going back through what Find found brings the list to each, however
/// far back: a line out of sight is drawn once it is current.
#[test]
fn find_brings_the_list_to_the_line_found() {
    use egui::accesskit::Role;
    let lines = (0..300)
        .map(|n| entry("main", &format!("line {n}")))
        .collect();
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(
            |ui, logs: &mut Logs| logs.show(ui),
            showing(lines, View::default()),
        );
    harness.run();
    assert!(
        harness.query_by_label("line 7").is_none(),
        "far out of sight"
    );
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Find")
        .type_text("line 7");
    harness.run();
    // 7, and 70 to 79; the oldest is 7.
    assert!(harness.query_by_label("1 of 11").is_some());
    for _ in 0..10 {
        harness.key_press(egui::Key::F3);
        harness.run();
    }
    assert!(harness.query_by_label("11 of 11").is_some());
    assert!(harness.query_by_label("line 7").is_some(), "brought to it");
}

/// What Find found is marked in the line, whatever its case, each run
/// split where a find starts or ends; a link stays a link, and a find
/// across two runs is marked in both.
#[test]
fn what_find_found_is_marked_in_the_line() {
    use hydra_ui::{RunLink, StyledRun};
    let plain = |text: &str| StyledRun {
        monospace: true,
        ..StyledRun::plain(text)
    };
    let link = StyledRun {
        link: Some(RunLink::Command {
            command: "look".to_owned(),
        }),
        ..plain("Archon")
    };
    let ground = "#ff000080";
    let marked = super::find::marked(
        vec![plain("An ice "), link, plain(" and an archon.")],
        "archon",
        ground,
    );
    let parts: Vec<(&str, bool)> = marked
        .iter()
        .map(|run| (run.text.as_str(), run.background.as_deref() == Some(ground)))
        .collect();
    assert_eq!(
        parts,
        [
            ("An ice ", false),
            ("Archon", true),
            (" and an ", false),
            ("archon", true),
            (".", false)
        ]
    );
    assert!(marked[1].link.is_some(), "a link stays a link");
    let across = super::find::marked(vec![plain("arch"), plain("on")], "archon", ground);
    assert!(across.iter().all(|run| run.background.is_some()));
}

/// Two searches run at once: the first, slower, answering last does not
/// put its lines under the second's words.
#[test]
fn an_older_search_answering_late_is_not_shown() {
    let mut logs = Logs::new("Nisugi", View::default());
    logs.ask_search("archon", false);
    logs.ask_search("kobold", false);
    let asked = searches(logs.take_asks());
    let found = |text: &str| Page {
        entries: vec![entry("main", text)],
        resume: None,
    };
    logs.answer(Reply::Found(
        asked[1].clone(),
        false,
        Ok(found("A kobold growls.")),
    ));
    logs.answer(Reply::Found(
        asked[0].clone(),
        false,
        Ok(found("The archon falls.")),
    ));
    let shown = logs
        .found
        .as_ref()
        .map(|found| found.entries[0].text.clone());
    assert_eq!(shown.as_deref(), Some("A kobold growls."));
}

/// A day's lines, as a read of the day answers them.
fn day_read(day: &str, lines: Vec<Entry>) -> Reply {
    Reply::Day(day.to_owned(), Ok((lines, Tail::default())))
}

/// The searches among `asks`.
fn searches(asks: Vec<Ask>) -> Vec<Search> {
    asks.into_iter()
        .filter_map(|ask| match ask {
            Ask::Search(search, _) => Some(search),
            _ => None,
        })
        .collect()
}

/// A search looks through the days chosen, put in order, and every day
/// when none is; and through the classes and senders ticked.
#[test]
fn a_search_looks_through_the_days_and_ticks_chosen() {
    let mut logs = Logs::new(
        "Nisugi",
        ticking(&[("combat", false), ("main", true)], false),
    );
    logs.ask_search("archon", false);
    let all = searches(logs.take_asks());
    assert_eq!(
        all[0].days,
        (String::new(), "9999-12-31".to_owned()),
        "every day"
    );
    assert_eq!(all[0].streams, Streams::classes(["main"]));
    logs.range = (Some("2026-09-21".to_owned()), Some("2026-09-20".to_owned()));
    logs.ask_search("archon", false);
    assert_eq!(
        searches(logs.take_asks())[0].days,
        ("2026-09-20".to_owned(), "2026-09-21".to_owned()),
        "put in order"
    );
}

/// A page more is asked once, from where the last stopped, and added to
/// what was found; a new search starts again.
#[test]
fn a_page_more_is_added_to_what_was_found() {
    let mut logs = Logs::new("Nisugi", View::default());
    logs.ask_search("archon", false);
    let search = searches(logs.take_asks()).remove(0);
    let resume = Resume {
        day: "2026-09-20".to_owned(),
        looked: 7,
    };
    logs.answer(Reply::Found(
        search.clone(),
        false,
        Ok(Page {
            entries: vec![entry("main", "the first")],
            resume: Some(resume.clone()),
        }),
    ));
    logs.load_more();
    assert_eq!(
        logs.take_asks(),
        [Ask::Search(search.clone(), Some(resume))]
    );
    logs.load_more();
    assert_eq!(logs.take_asks(), [], "asked once");
    logs.answer(Reply::Found(
        search,
        true,
        Ok(Page {
            entries: vec![entry("main", "the second")],
            resume: None,
        }),
    ));
    let texts: Vec<&str> = logs
        .found
        .as_ref()
        .map(|found| found.entries.iter().map(|e| e.text.as_str()).collect())
        .unwrap_or_default();
    assert_eq!(texts, ["the first", "the second"]);
}

/// The results are grouped by day, a heading above each day's: each place
/// in the list is a heading or a row, and each row has its place.
#[test]
fn the_results_are_grouped_by_day() {
    use super::around::{self, Item};
    let mut lines = vec![entry("main", "one"), entry("main", "two")];
    let mut older = entry("main", "three");
    older.day = "2026-09-19".to_owned();
    lines.push(older);
    let mut sifted = Filtered::default();
    let rows = sifted.of(&lines, 0, &View::default(), None);
    let groups = around::groups(rows);
    let days: Vec<(&str, usize)> = groups.iter().map(|g| (g.day.as_str(), g.count)).collect();
    assert_eq!(days, [("2026-09-20", 2), ("2026-09-19", 1)]);
    let places: Vec<String> = (0..5)
        .map(|place| match around::item(&groups, place) {
            Item::Day(group) => group.day.clone(),
            Item::Row(row) => row.to_string(),
        })
        .collect();
    assert_eq!(places, ["2026-09-20", "0", "1", "2026-09-19", "2"]);
    assert_eq!(
        (0..3)
            .map(|row| around::place_of(&groups, row))
            .collect::<Vec<_>>(),
        [1, 2, 4]
    );
}

/// The lines around a result: five each side at first, five more on
/// *More*, read again only past what was read and the day holds more.
#[test]
fn more_lines_around_a_result_are_read_only_past_what_was() {
    use super::around::{Context, READ, STEP};
    let lines: Vec<Entry> = (0..200)
        .map(|n| entry("main", &format!("line {n}")))
        .collect();
    let mut context = Context::new(Hit::of(&lines[100]));
    assert!(context.shown().is_none(), "not read yet");
    context.heard(lines[50..=150].to_vec(), 50);
    let (rows, at) = context.shown().expect("read");
    assert_eq!((rows.len(), at), (2 * STEP + 1, STEP));
    for _ in 0..(READ / STEP - 1) {
        assert!(!context.widen(), "within what was read");
    }
    assert!(context.widen(), "past it");
    assert_eq!(context.asked, READ + STEP + READ);
    // A day whose lines were all read is read no more.
    let mut short = Context::new(Hit::of(&lines[3]));
    short.heard(lines[..8].to_vec(), 3);
    for _ in 0..(READ / STEP + 2) {
        assert!(!short.widen());
    }
}

/// A result clicked shows the lines around it under the results; *Show in
/// day* takes *Recent* to its day and marks it there, and Find carries on
/// from it.
#[test]
fn a_result_picked_is_shown_around_and_in_its_day() {
    use egui::accesskit::Role;
    let day: Vec<Entry> = (0..10)
        .map(|n| entry("main", &format!("archon {n}")))
        .collect();
    let mut logs = showing(Vec::new(), View::default());
    // Answered through the inbox, as a read answers: what stops the spinner.
    let inbox = logs.inbox();
    logs.tab = super::Tab::Search;
    logs.ask_search("archon", false);
    let search = searches(logs.take_asks()).remove(0);
    crate::logs::lock(&inbox).push(Reply::Found(
        search,
        false,
        Ok(Page {
            entries: day.iter().rev().cloned().collect(),
            resume: None,
        }),
    ));
    let mut harness = Harness::builder()
        .with_size((1000.0, 700.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), logs);
    harness.run();
    assert!(
        harness.query_by_label("2026-09-20 · 10 found").is_some(),
        "a heading above the day's"
    );
    harness.get_by_label("archon 3").click();
    harness.run();
    let hit = Hit::of(&day[3]);
    assert!(
        harness
            .state_mut()
            .take_asks()
            .contains(&Ask::Around(hit.clone(), super::around::READ))
    );
    crate::logs::lock(&inbox).push(Reply::Around(hit.clone(), Ok(Some((day.clone(), 3)))));
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Around 2026-09-20")
            .is_some()
    );
    harness.get_by_label("Show in day").click();
    harness.run();
    assert_eq!(harness.state().tab, super::Tab::Recent);
    crate::logs::lock(&inbox).push(day_read("2026-09-20", day.clone()));
    harness.run();
    assert!(
        harness
            .query_by_label("Marked: the line at 19:07:05")
            .is_some()
    );
    // Find from the line marked: six newer than it, so the seventh.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Find")
        .type_text("archon");
    harness.run();
    harness.run();
    assert!(harness.query_by_label("7 of 10").is_some());
}

/// `text`, a main line written at `at`.
fn entry_at(at: &str, text: &str) -> Entry {
    Entry {
        at: at.to_owned(),
        ..entry("main", text)
    }
}

/// Today's day is read on a second apart while *Recent* shows it, from
/// where the last read stopped, and what came is added; a read from before
/// the day was read again is dropped. Another day is not read on, and a
/// read on is no wait to show.
#[test]
fn today_is_read_on_as_it_is_played() {
    let today = "2026-09-20";
    let mut logs = Logs::new("Nisugi", View::default());
    let _ = logs.take_asks();
    logs.answer(Reply::Days(Ok((
        vec![(today.to_owned(), Some(10))],
        hydra_session::player_log::archive::Usage::default(),
    ))));
    let _ = logs.take_asks();
    assert_eq!(logs.follow_today(0.0, today), None, "not read yet");
    logs.answer(day_read(today, vec![entry("main", "one")]));
    let waiting = logs.waiting;
    assert!(logs.follow_today(0.0, today).is_some());
    assert_eq!(
        logs.take_asks(),
        [Ask::More(today.to_owned(), Tail::default())]
    );
    assert_eq!(logs.waiting, waiting, "no wait to show");
    assert!(logs.follow_today(0.5, today).is_none(), "one out at a time");
    logs.take_replies();
    logs.answer(Reply::More(
        today.to_owned(),
        Tail::default(),
        Ok((vec![entry("main", "two")], Tail::default())),
    ));
    assert_eq!(logs.lines.len(), 2, "what came, added");
    assert_eq!(
        logs.follow_today(0.5, today),
        Some(std::time::Duration::from_secs_f64(0.5)),
        "a second after the last"
    );
    assert!(logs.take_asks().is_empty());
    let _ = logs.follow_today(1.0, today);
    assert_eq!(logs.take_asks().len(), 1);
    // Read again meanwhile: the read on from before it is dropped.
    logs.answer(day_read(
        today,
        vec![entry("main", "one"), entry("main", "two")],
    ));
    logs.answer(Reply::More(
        "2026-09-19".to_owned(),
        Tail::default(),
        Ok((vec![entry("main", "elsewhere")], Tail::default())),
    ));
    assert_eq!(logs.lines.len(), 2);
    assert_eq!(logs.follow_today(5.0, "2026-09-21"), None, "not today");
}

/// A time typed as a player types one, as the log writes one.
#[test]
fn a_time_typed_is_read_as_the_log_writes_one() {
    use super::draw::time_of;
    assert_eq!(time_of("12").as_deref(), Some("12:00:00"));
    assert_eq!(time_of(" 9:05 ").as_deref(), Some("09:05:00"));
    assert_eq!(time_of("23:59:59").as_deref(), Some("23:59:59"));
    for not in ["24", "12:60", "12:00:60", "noon", "1:2:3:4", ""] {
        assert_eq!(time_of(not), None, "{not}");
    }
}

/// *Go to* marks the first line shown at or after the time typed, and
/// brings the list to it.
#[test]
fn go_to_marks_the_first_line_at_or_after_a_time() {
    use egui::accesskit::Role;
    let lines = vec![
        entry_at("12:05:00.000", "before"),
        entry_at("12:12:30.000", "the first after"),
        entry_at("12:20:00.000", "later"),
    ];
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(
            |ui, logs: &mut Logs| logs.show(ui),
            showing(lines, View::default()),
        );
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Go to")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Go to")
        .type_text("12:12");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert!(
        harness
            .query_by_label("Marked: the line at 12:12:30")
            .is_some()
    );
}

/// A click selects a line, a Shift+click the lines from it to another;
/// *Copy* copies them as shown, and × lets them go.
#[test]
fn lines_selected_are_copied_as_shown() {
    let lines = vec![
        entry_at("12:00:01.000", "one"),
        entry_at("12:00:02.000", "two"),
        entry_at("12:00:03.000", "three"),
        entry_at("12:00:04.000", "four"),
    ];
    let view = View {
        show: Show {
            class: false,
            ..Show::default()
        },
        ..View::default()
    };
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), showing(lines, view));
    harness.run();
    harness.get_by_label("two").click();
    harness.run();
    assert!(harness.query_by_label("1 line selected").is_some());
    harness
        .get_by_label("four")
        .click_modifiers(egui::Modifiers::SHIFT);
    harness.run();
    assert!(harness.query_by_label("3 lines selected").is_some());
    harness.get_by_label("Copy").click();
    harness.step();
    let copied: Vec<&String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(copied, ["12:00:02 two\n12:00:03 three\n12:00:04 four\n"]);
    harness.run();
    harness.get_by_label("×").click();
    harness.run();
    assert!(harness.query_by_label_contains("selected").is_none());
}

/// Lines the log could not keep up with are said, so a day read back is
/// not taken for whole.
#[test]
fn lines_the_log_dropped_are_said() {
    let mut logs = Logs::new("Nisugi", View::default());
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
    let mut logs = Logs::new("Nisugi", View::default());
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
    crate::logs::lock(&inbox).push(day_read("2026-09-20", vec![archon, east]));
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
    let mut logs = Logs::new("Nisugi", View::default());
    let _ = logs.take_asks();
    logs.answer(Reply::Days(Ok((
        vec![("2026-09-21".to_owned(), Some(2048))],
        hydra_session::player_log::archive::Usage::default(),
    ))));
    assert_eq!(logs.take_asks(), [Ask::Day("2026-09-21".to_owned())]);
    logs.answer(day_read(
        "2026-09-21",
        vec![Entry {
            day: "2026-09-21".to_owned(),
            at: "12:00:00.000".to_owned(),
            stream: "main".to_owned(),
            text: "A kobold arrives.".to_owned(),
            links: Vec::new(),
        }],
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

/// A right-click on a line of the game's offers the streams the lines like
/// it can be sent to, the player's own among them, its own not: one picked
/// makes the rule, from the stream the log says the game sent it to, for
/// the Streams page. A command has no such menu.
#[test]
fn a_logged_line_right_clicked_is_sent_to_another_stream() {
    use hydra_session::player_log::{Does, LogLink};
    let mut howl = entry("main/combat", "A grey warg howls 3 times.");
    howl.links.push(LogLink {
        from: 2,
        to: 11,
        does: Does::Object {
            exist: "1".to_owned(),
            noun: "warg".to_owned(),
            coord: None,
        },
    });
    let mut logs = showing(vec![howl, entry("cmd/player", "look")], View::default());
    logs.own_streams = vec!["noise".to_owned()];
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), logs);
    harness.run();
    harness.get_by_label("look").click_secondary();
    harness.run();
    assert!(
        harness.query_by_label("Send lines like this to:").is_none(),
        "a command's"
    );
    harness
        .get_by_label("A grey warg howls 3 times.")
        .click_secondary();
    harness.run();
    assert!(
        harness.query_by_label("noise").is_some(),
        "the player's own"
    );
    harness.get_by_label("Ambients").click();
    harness.run();
    let brought = harness.state_mut().take_brought().expect("a rule");
    assert_eq!(
        brought.rule.regex.as_deref(),
        Some(r"^.+? howls [\d,]+ times\.$")
    );
    assert_eq!(
        brought.rule.from.as_deref(),
        Some("main"),
        "the stream the game sent it to"
    );
    assert!(
        harness.query_by_label("Send lines like this to:").is_none(),
        "closed"
    );
}

/// A line written with no class, before a rule that takes it was made, is
/// read back in the stream the rules give it now: shown in its class, and
/// exported in it. A line the rules take only in a fight is left as it was
/// written.
#[test]
fn a_past_line_is_read_back_in_the_stream_the_rules_give_it_now() {
    use hydra_session::stream_rules::{Compiled, Rule, Rules};
    let root = temp_dir("sorted-again");
    file(
        &root,
        "2026-09-20",
        &[("main", "A warg howls."), ("main", "You swing at a warg.")],
    )
    .expect("write");
    let howls = Rule {
        text: Some("howl".to_owned()),
        regex: None,
        ..Rule::like(Some("main"), "", &[], "ambients")
    };
    let (rules, _) = Compiled::new(&Rules {
        loot_given: true,
        rules: vec![Rule::fighting(), howls],
    });
    let Reply::Day(_, Ok((lines, _))) =
        run(&root, ("Nisugi", &rules), Ask::Day("2026-09-20".to_owned()))
    else {
        panic!("a day");
    };
    let tags: Vec<&str> = lines.iter().map(|line| line.stream.as_str()).collect();
    assert_eq!(tags, ["main/ambients", "main"]);
    let Reply::Exported(Ok(done)) = run(
        &root,
        ("Nisugi", &rules),
        Ask::Export(
            "2026-09-20".to_owned(),
            "2026-09-20".to_owned(),
            Streams::classes(["ambients"]),
            Parts::default(),
        ),
    ) else {
        panic!("an export");
    };
    assert_eq!(done.lines, 1);
    let _ = std::fs::remove_dir_all(&root);
}

/// The highlights paint and hide the lines as the story does, by their
/// words alone: a line a rule hides is left out, and shown again with
/// *Highlights* off; the highlights' generation sifts the rows again.
#[test]
fn the_highlights_hide_a_line_as_the_story_hides_it() {
    use hydra_ui::highlight::{HighlightFile, Matcher};
    let file = HighlightFile::parse(concat!(
        "[highlight.quiet]
",
        "text = \"bull-rush\"
",
        "squelch = true
",
        "[highlight.rested]
",
        "text = \"rested\"
",
        "color = \"#00ff00\"
",
    ))
    .unwrap();
    let (matcher, problems) = Matcher::new(&file, "GS3:Nisugi");
    assert!(problems.is_empty(), "{problems:?}");
    let lines = vec![
        entry("main", "You feel fully rested."),
        entry("main/combat", "You bull-rush an ice archon."),
    ];
    let mut sifted = Filtered::default();
    let hidden = sifted.of(&lines, 0, &View::default(), Some((1, &matcher)));
    assert_eq!(hidden.len(), 1, "the hidden line is left out");
    assert_eq!(
        hidden.get(0).map(|(entry, _)| entry.text.as_str()),
        Some("You feel fully rested.")
    );
    let shown = sifted.of(&lines, 0, &View::default(), None);
    assert_eq!(
        shown.len(),
        2,
        "with the highlights off every line is shown"
    );

    let mut logs = showing(lines, View::default());
    logs.highlight_with((1, std::sync::Arc::new(matcher)));
    assert_eq!(logs.highlights_generation(), Some(1));
    let mut harness = Harness::builder()
        .with_size((1000.0, 640.0))
        .build_ui_state(|ui, logs: &mut Logs| logs.show(ui), logs);
    harness.run();
    assert!(harness.query_by_label("You feel fully rested.").is_some());
    assert!(
        harness
            .query_by_label("You bull-rush an ice archon.")
            .is_none(),
        "hidden by its highlight"
    );
    harness.state_mut().view.show.highlights = false;
    harness.run();
    assert!(
        harness
            .query_by_label("You bull-rush an ice archon.")
            .is_some(),
        "shown with Highlights off"
    );
}

/// Blank lines read back are the game's spacing: *Dedup* never folds a
/// run of them.
#[test]
fn dedup_leaves_blank_lines_alone() {
    let lines = vec![
        entry("main", "first"),
        entry("main", ""),
        entry("main", ""),
        entry("main", "second"),
    ];
    let mut sifted = Filtered::default();
    let folded = sifted.of(&lines, 0, &ticking(&[], true), None);
    assert_eq!(folded.len(), 4);
}
