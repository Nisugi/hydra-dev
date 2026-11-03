//! The player log's reader.
//!
//! Day-files are written by hand, under dates chosen here, because the writer
//! takes its day from the wall clock and a suite cannot cross midnight. The
//! one test that needs the writer itself is the flush, and it runs the real
//! writer task.

use std::fs;
use std::path::{Path, PathBuf};

use hydra_session::player_log::reader::{self, MAX_HITS, Moment, Pattern, Streams};
use hydra_session::player_log::writer::{self, PlayerWriter};
use hydra_session::{LogLine, PlayerLog};

/// A directory of this test's own; see `player_log_writer.rs` on why.
fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hydra-player-log-reader-{test}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

/// Write `lines` as `day`'s file for Nisugi, each ended by a newline.
fn day(root: &Path, day: &str, lines: &[&str]) -> std::io::Result<()> {
    let path = writer::day_path(root, "Nisugi", day);
    fs::create_dir_all(path.parent().unwrap_or(root))?;
    let mut text = lines.join("\n");
    text.push('\n');
    fs::write(path, text)
}

fn texts(entries: &[reader::Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.text.as_str()).collect()
}

#[test]
fn days_are_listed_newest_first_and_other_files_are_not_days() {
    let root = temp_dir("days");
    day(&root, "2026-09-20", &["[01:00:00.000][main] a"]).expect("write");
    day(&root, "2026-09-21", &["[01:00:00.000][main] b"]).expect("write");
    let dir = writer::dir(&root, "Nisugi");
    fs::write(dir.join("notes.log"), "not a day\n").expect("write");
    fs::write(dir.join("nisugi_2026-09-22.txt"), "not a log\n").expect("write");

    assert_eq!(
        reader::days(&root, "Nisugi").expect("list"),
        ["2026-09-21", "2026-09-20"]
    );
    assert!(reader::days(&root, "Nobody").expect("list").is_empty());
}

#[test]
fn a_half_written_last_line_and_a_stray_line_are_not_read() {
    // The writer ends every line with a newline, so a last line without one
    // is still being written; read, it would show half a sentence as whole.
    let root = temp_dir("partial");
    let path = writer::day_path(&root, "Nisugi", "2026-09-21");
    fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    fs::write(
        &path,
        "[06:00:00.000][main] whole\nhand-edited junk\n[06:00:01.000][main] half a li",
    )
    .expect("write");

    let entries = reader::read_day(&root, "Nisugi", "2026-09-21").expect("read");
    assert_eq!(texts(&entries), ["whole"]);
    assert_eq!(entries[0].day, "2026-09-21");
    assert!(
        reader::read_day(&root, "Nisugi", "2026-01-01")
            .expect("a missing day is no lines, not an error")
            .is_empty()
    );
}

#[test]
fn the_tail_reaches_back_across_days_and_keeps_order() {
    let root = temp_dir("tail");
    day(
        &root,
        "2026-09-20",
        &["[23:59:58.000][main] one", "[23:59:59.000][thoughts] two"],
    )
    .expect("write");
    day(
        &root,
        "2026-09-21",
        &["[00:00:01.000][main] three", "[00:00:02.000][main] four"],
    )
    .expect("write");

    let all = reader::tail(&root, "Nisugi", 3, &Streams::all()).expect("tail");
    assert_eq!(texts(&all), ["two", "three", "four"]);

    let thoughts = reader::tail(&root, "Nisugi", 3, &Streams::only(["thoughts"])).expect("tail");
    assert_eq!(
        texts(&thoughts),
        ["two"],
        "the filter applies before the count"
    );
}

#[test]
fn a_window_is_chosen_by_stamp_across_midnight_and_excludes_its_end() {
    // A window approximated by a line count reaches back 6 of 11 minutes on
    // a busy character. The busy minute here holds
    // more lines than the whole window asked for elsewhere.
    let root = temp_dir("window");
    let mut busy = vec!["[23:50:00.000][main] before"];
    busy.extend(std::iter::repeat_n("[23:58:30.000][main] busy", 50));
    busy.push("[23:59:00.000][main] in, yesterday");
    day(&root, "2026-09-20", &busy).expect("write");
    day(
        &root,
        "2026-09-21",
        &[
            "[00:01:00.000][main] in, today",
            "[00:02:00.000][main] the end, excluded",
        ],
    )
    .expect("write");

    let found = reader::window(
        &root,
        "Nisugi",
        &Moment::new("2026-09-20", "23:58"),
        &Moment::new("2026-09-21", "00:02"),
        &Streams::all(),
    )
    .expect("window");
    assert!(!found.more);
    assert_eq!(found.entries.len(), 52);
    assert_eq!(found.entries[0].text, "busy");
    assert_eq!(
        texts(&found.entries[50..]),
        ["in, yesterday", "in, today"],
        "in time order, the end excluded, the line before the start left out"
    );
}

#[test]
fn a_window_stops_at_the_cap_and_says_there_was_more() {
    let root = temp_dir("window-cap");
    let lines: Vec<String> = (0..=MAX_HITS)
        .map(|i| format!("[06:00:00.000][main] line {i}"))
        .collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    day(&root, "2026-09-21", &lines).expect("write");

    let found = reader::window(
        &root,
        "Nisugi",
        &Moment::new("2026-09-21", "00"),
        &Moment::new("2026-09-22", "00"),
        &Streams::all(),
    )
    .expect("window");
    assert_eq!(found.entries.len(), MAX_HITS);
    assert!(found.more, "a capped read must say it was capped");
    assert_eq!(
        found.entries[0].text, "line 0",
        "the first of them, in order"
    );
}

#[test]
fn search_finds_text_ignoring_case_newest_first() {
    let root = temp_dir("search");
    day(
        &root,
        "2026-09-20",
        &[
            "[06:00:00.000][main] A Kobold attacks!",
            "[06:00:01.000][main] [Wehnimer's Landing, Town Square]",
        ],
    )
    .expect("write");
    day(
        &root,
        "2026-09-21",
        &[
            "[07:00:00.000][main/combat] You swing at a kobold.",
            "[07:00:01.000][thoughts] [General]-GSIV:Someone: \"kobolds!\"",
        ],
    )
    .expect("write");

    let pattern = Pattern::literal("kobold").expect("a literal");
    let found = reader::search(&root, "Nisugi", &pattern, &Streams::all(), None).expect("search");
    assert_eq!(
        texts(&found.entries),
        [
            "[General]-GSIV:Someone: \"kobolds!\"",
            "You swing at a kobold.",
            "A Kobold attacks!"
        ]
    );

    // A bracket in the text is text: the room title is found as written.
    let title = Pattern::literal("[wehnimer's").expect("a literal");
    let found = reader::search(&root, "Nisugi", &title, &Streams::all(), None).expect("search");
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].stream, "main");
}

#[test]
fn a_stream_is_matched_by_either_half_of_its_tag() {
    // `main/combat` is where the game sent it and what our definitions made
    // of it. Asking for `main` must not lose combat, and
    // asking for `combat` must not bring back the rest of `main`.
    assert!(Streams::only(["main"]).admits("main/combat"));
    assert!(Streams::only(["main"]).admits("main"));
    assert!(Streams::only(["combat"]).admits("main/combat"));
    assert!(!Streams::only(["combat"]).admits("main"));
    assert!(
        Streams::only(["spells"]).admits("Spells"),
        "case does not matter"
    );
    assert!(
        !Streams::only(["mai"]).admits("main"),
        "a part is whole, not a prefix"
    );
    assert!(Streams::all().admits("anything"));
    // By class, the tag's last part alone: the log window's ticks.
    assert!(!Streams::classes(["main"]).admits("main/combat"));
    assert!(Streams::classes(["main"]).admits("main"));
    assert!(Streams::classes(["combat"]).admits("main/combat"));
    // A command is of the commands' class whoever sent it, one logged
    // before senders were kept too.
    for tag in ["cmd", "cmd/player", "cmd/lich"] {
        assert!(Streams::classes(["cmd"]).admits(tag), "{tag}");
    }
    assert!(!Streams::classes(["lich"]).admits("cmd/lich"));
}

/// The commands of the senders left out are not kept, whatever else is;
/// a command logged before senders were kept has none to leave out.
#[test]
fn the_commands_of_a_sender_left_out_are_not_kept() {
    let streams = Streams::all().without_senders(["lich"]);
    assert!(!streams.admits("cmd/lich"));
    assert!(streams.admits("cmd/player"));
    assert!(streams.admits("cmd"));
    assert!(streams.admits("main"));
    let commands = Streams::classes(["cmd"]).without_senders(["travel", "Lich"]);
    assert!(!commands.admits("cmd/lich"), "case does not matter");
    assert!(!commands.admits("cmd/travel"));
    assert!(commands.admits("cmd/player"));
    assert!(!commands.admits("main"));
}

/// A search of a range of days leaves the days outside it, and goes on a
/// page at a time: each the next lines found, newest first, until none is
/// left.
#[test]
fn a_search_of_days_goes_a_page_at_a_time() {
    let root = temp_dir("search-days");
    day(
        &root,
        "2026-09-25",
        &["[06:00:00.000][main] outside: an archon"],
    )
    .expect("write");
    let many: Vec<String> = (0..reader::MAX_HITS + 5)
        .map(|n| format!("[06:00:00.000][main] archon {n}"))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    day(&root, "2026-09-26", &many).expect("write");
    day(
        &root,
        "2026-09-27",
        &[
            "[06:00:00.000][main] an archon arrives",
            "[06:00:01.000][main] a rock",
        ],
    )
    .expect("write");
    let pattern = Pattern::literal("ARCHON").expect("a pattern");
    let range = ("2026-09-26", "2026-09-27");
    let first = reader::search_days(
        &root,
        "Nisugi",
        (&pattern, &Streams::all()),
        range,
        None,
        None,
    )
    .expect("a page");
    assert_eq!(first.entries.len(), reader::MAX_HITS);
    assert_eq!(first.entries[0].text, "an archon arrives", "newest first");
    assert_eq!(
        first.entries[1].text,
        format!("archon {}", reader::MAX_HITS + 4)
    );
    let resume = first.resume.expect("more");
    let next = reader::search_days(
        &root,
        "Nisugi",
        (&pattern, &Streams::all()),
        range,
        Some(&resume),
        None,
    )
    .expect("a page");
    let texts: Vec<&str> = next.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "archon 5", "archon 4", "archon 3", "archon 2", "archon 1", "archon 0"
        ],
        "the rest, none twice, none from outside the days"
    );
    assert_eq!(next.resume, None);
    let _ = fs::remove_dir_all(&root);
}

/// A day read and then read on from where it stopped gives only the lines
/// written since, whole: a line still being written waits for its newline.
#[test]
fn a_day_read_on_gives_only_the_lines_written_since() {
    use std::io::Write as _;
    let root = temp_dir("read-on");
    day(&root, "2026-09-26", &["[06:00:00.000][main] one"]).expect("write");
    let (first, tail) =
        reader::read_day_from(&root, "Nisugi", "2026-09-26", None).expect("the day");
    assert_eq!(texts(&first), ["one"]);
    let (none, same) =
        reader::read_day_from(&root, "Nisugi", "2026-09-26", Some(&tail)).expect("on");
    assert!(none.is_empty(), "nothing written since");
    assert_eq!(same, tail);
    let path = writer::day_path(&root, "Nisugi", "2026-09-26");
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("open");
    file.write_all(b"[06:00:01.000][main] two\n[06:00:02.000][main] thr")
        .expect("append");
    let (next, tail) =
        reader::read_day_from(&root, "Nisugi", "2026-09-26", Some(&same)).expect("on");
    assert_eq!(texts(&next), ["two"], "the half-written line waits");
    file.write_all(b"ee\n").expect("append");
    let (last, _) = reader::read_day_from(&root, "Nisugi", "2026-09-26", Some(&tail)).expect("on");
    assert_eq!(texts(&last), ["three"]);
    let _ = fs::remove_dir_all(&root);
}

/// The lines around one, as they were written: as many before and after
/// as asked, fewer at the day's ends, and where it is among them.
#[test]
fn the_lines_around_one_are_read() {
    let root = temp_dir("around");
    let lines: Vec<String> = (0..20)
        .map(|n| format!("[06:00:{n:02}.000][main] line {n}"))
        .collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    day(&root, "2026-09-26", &lines).expect("write");
    let all = reader::read_day(&root, "Nisugi", "2026-09-26").expect("the day");
    let one = |n: usize| {
        (
            all[n].at.as_str(),
            all[n].stream.as_str(),
            all[n].text.as_str(),
        )
    };
    let (got, at) = reader::around(&root, "Nisugi", "2026-09-26", one(10), (3, None))
        .expect("read")
        .expect("found");
    assert_eq!(
        texts(&got),
        [
            "line 7", "line 8", "line 9", "line 10", "line 11", "line 12", "line 13"
        ]
    );
    assert_eq!(at, 3);
    let (got, at) = reader::around(&root, "Nisugi", "2026-09-26", one(1), (3, None))
        .expect("read")
        .expect("found");
    assert_eq!(
        texts(&got),
        ["line 0", "line 1", "line 2", "line 3", "line 4"]
    );
    assert_eq!(at, 1, "fewer before at the day's start");
    assert_eq!(
        reader::around(
            &root,
            "Nisugi",
            "2026-09-26",
            ("00:00:00.000", "main", "gone"),
            (3, None)
        )
        .expect("read"),
        None
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_regex_searches_as_written_and_a_bad_one_is_told() {
    let root = temp_dir("regex");
    day(
        &root,
        "2026-09-21",
        &[
            "[06:00:00.000][main] You gain 12 experience.",
            "[06:00:01.000][main] you gain nothing.",
        ],
    )
    .expect("write");

    let pattern = Pattern::regex(r"^You gain \d+").expect("an expression");
    let found = reader::search(&root, "Nisugi", &pattern, &Streams::all(), None).expect("search");
    assert_eq!(texts(&found.entries), ["You gain 12 experience."]);

    assert!(Pattern::regex("(unclosed").is_err());
}

#[test]
fn a_search_since_a_day_leaves_the_days_before_it() {
    let root = temp_dir("since");
    day(&root, "2026-09-20", &["[06:00:00.000][main] old gem"]).expect("write");
    day(&root, "2026-09-21", &["[06:00:00.000][main] new gem"]).expect("write");

    let pattern = Pattern::literal("gem").expect("a literal");
    let found = reader::search(
        &root,
        "Nisugi",
        &pattern,
        &Streams::all(),
        Some("2026-09-21"),
    )
    .expect("search");
    assert_eq!(texts(&found.entries), ["new gem"]);
}

#[test]
fn a_search_stops_at_the_cap_and_says_there_was_more() {
    let root = temp_dir("search-cap");
    let lines: Vec<String> = (0..=MAX_HITS)
        .map(|i| format!("[06:00:00.000][main] gem {i}"))
        .collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    day(&root, "2026-09-21", &lines).expect("write");

    let pattern = Pattern::literal("gem").expect("a literal");
    let found = reader::search(&root, "Nisugi", &pattern, &Streams::all(), None).expect("search");
    assert_eq!(found.entries.len(), MAX_HITS);
    assert!(found.more);
    assert_eq!(
        found.entries[0].text,
        format!("gem {MAX_HITS}"),
        "newest first"
    );
}

/// **Reads flush the writer first**, or a search of the live
/// session misses its last second. Time is paused, so the writer's own 1 s
/// timer cannot be what put the line on disk: were the flush request ignored,
/// `flush` would wait out its timeout, time would jump, the timer would fire,
/// and `flush` would still answer `false`.
#[tokio::test(start_paused = true)]
async fn a_flush_puts_what_was_recorded_on_disk_before_the_read() {
    let root = temp_dir("flush");
    let (log, sink) = PlayerLog::new();
    let task = tokio::spawn(PlayerWriter::new(&root, "Nisugi").run(sink));

    log.record(LogLine {
        at: "06:47:12.481".to_owned(),
        stream: "main".to_owned(),
        text: "the very last thing".to_owned(),
        links: Vec::new(),
    });
    assert!(log.flush().await, "the writer answers a flush");

    let today = reader::days(&root, "Nisugi").expect("list");
    assert_eq!(today.len(), 1);
    let entries = reader::read_day(&root, "Nisugi", &today[0]).expect("read");
    assert_eq!(texts(&entries), ["the very last thing"]);

    drop(log);
    task.await.expect("the writer ends once the log is dropped");
}

#[tokio::test(start_paused = true)]
async fn a_flush_with_no_writer_says_so_rather_than_waiting_for_ever() {
    let (log, sink) = PlayerLog::new();
    drop(sink);
    assert!(!log.flush().await);
}

/// A line written with no class, before a rule that takes it was made, is
/// read back in the stream the rules give it now: in a day, in a search by
/// class, and around a result. A line written with a class, a command, and
/// one the rules take only in a fight are left as written; so is the file.
#[test]
fn a_past_line_is_read_back_as_the_rules_sort_it_now() {
    use hydra_session::stream_rules::{Compiled, Rule, Rules};
    let root = temp_dir("sorted-again");
    let written = [
        "[06:00:00.000][main] A warg howls.",
        "[06:00:01.000][main/combat] A warg howls at you!",
        "[06:00:02.000][cmd/player] howl",
        "[06:00:03.000][main] You swing at a warg.",
    ];
    day(&root, "2026-09-26", &written).expect("write");
    let howls = Rule {
        text: Some("howl".to_owned()),
        regex: None,
        ..Rule::like(Some("main"), "", &[], "ambients")
    };
    let (rules, problems) = Compiled::new(&Rules {
        loot_given: true,
        rules: vec![Rule::fighting(), howls],
    });
    assert!(problems.is_empty(), "{problems:?}");
    let mut lines = reader::read_day(&root, "Nisugi", "2026-09-26").expect("the day");
    reader::sort_again(&mut lines, &rules);
    let tags: Vec<&str> = lines.iter().map(|e| e.stream.as_str()).collect();
    assert_eq!(tags, ["main/ambients", "main/combat", "cmd/player", "main"]);
    let pattern = Pattern::literal("warg").expect("a pattern");
    let found = reader::search_days(
        &root,
        "Nisugi",
        (&pattern, &Streams::classes(["ambients"])),
        ("2026-09-26", "2026-09-26"),
        None,
        Some(&rules),
    )
    .expect("a page");
    assert_eq!(texts(&found.entries), ["A warg howls."]);
    let (around, at) = reader::around(
        &root,
        "Nisugi",
        "2026-09-26",
        ("06:00:00.000", "main/ambients", "A warg howls."),
        (1, Some(&rules)),
    )
    .expect("read")
    .expect("found by the class it is read back in");
    assert_eq!((around.len(), at), (2, 0));
    let file =
        fs::read_to_string(writer::day_path(&root, "Nisugi", "2026-09-26")).expect("the file");
    assert!(file.contains("[main] A warg howls."), "the file as written");
    let _ = fs::remove_dir_all(&root);
}

/// A line written with blank lines before it is read back under them,
/// each a line of its own with no text, and its links are where they sit
/// in the text without the marks.
#[test]
fn blank_lines_carried_by_a_line_are_read_back_above_it() {
    use hydra_session::player_log::{Does, LogLink, links};
    let root = temp_dir("blanks");
    let rock = links::written(
        &writer::with_blanks(2, "You see a rock."),
        &[LogLink {
            from: 12,
            to: 18,
            does: Does::Object {
                exist: "1".to_owned(),
                noun: "rock".to_owned(),
                coord: None,
            },
        }],
    );
    day(
        &root,
        "2026-09-20",
        &[
            "[19:07:05.000][main] first",
            &format!("[19:07:05.100][main] {rock}"),
            &format!("[19:07:05.200][main] {}", writer::with_blanks(1, "last")),
        ],
    )
    .unwrap();
    let entries = reader::read_day(&root, "Nisugi", "2026-09-20").unwrap();
    assert_eq!(
        texts(&entries),
        ["first", "", "", "You see a rock.", "", "last"]
    );
    let rock = &entries[3];
    assert_eq!((rock.links[0].from, rock.links[0].to), (8, 14));
    assert_eq!(
        entries[1].at, "19:07:05.100",
        "a blank is at its line's time"
    );
    assert!(entries[1].links.is_empty());
    let _ = fs::remove_dir_all(&root);
}
