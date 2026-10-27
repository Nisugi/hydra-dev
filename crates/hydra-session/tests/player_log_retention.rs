//! The player log: how long it is kept, and export.

use std::fs;
use std::path::{Path, PathBuf};

use hydra_net::eastern;
use hydra_session::player_log::archive::{self, Archive};
use hydra_session::player_log::reader::{self, Streams};
use hydra_session::player_log::retention;
use hydra_session::player_log::writer::{self, Adopted};

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hydra-player-log-retention-{test}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    dir
}

/// Write Nisugi's file for `key` with these `(tag, text)` lines.
fn file(root: &Path, key: &str, lines: &[(&str, &str)]) -> std::io::Result<()> {
    let path = writer::day_path(root, "Nisugi", key);
    fs::create_dir_all(path.parent().unwrap_or(root))?;
    let mut body = String::new();
    for (tag, text) in lines {
        body.push_str("[12:00:00.000][");
        body.push_str(tag);
        body.push_str("] ");
        body.push_str(text);
        body.push('\n');
    }
    fs::write(path, body)
}

#[test]
fn keeping_days_counts_today_and_zero_is_forever() {
    assert_eq!(
        retention::first_kept("2026-09-29", 1).as_deref(),
        Some("2026-09-29")
    );
    assert_eq!(
        retention::first_kept("2026-09-29", 30).as_deref(),
        Some("2026-08-31")
    );
    assert_eq!(retention::first_kept("2026-09-29", 0), None);
}

#[test]
fn what_goes_is_previewed_and_the_preview_is_what_goes() {
    let root = temp_dir("prune");
    file(&root, "2026-06-10", &[("main", "june")]).expect("write");
    file(&root, "2026-08-31", &[("main", "the last of august")]).expect("write");
    file(&root, "2026-09-28", &[("main", "yesterday")]).expect("write");
    // June goes into an archive; August stays plain (the sweep is monthly and
    // runs in August's own month here, so only June is closed).
    archive::sweep(
        &root,
        "Nisugi",
        Archive::Monthly,
        eastern::midnight((2026, 8, 31)) + 3600,
    )
    .expect("sweep");

    let doomed = retention::doomed(&root, "Nisugi", 30, "2026-09-29").expect("preview");
    let names: Vec<String> = doomed
        .iter()
        .filter_map(|d| d.path.file_name()?.to_str().map(str::to_owned))
        .collect();
    assert_eq!(
        names,
        ["nisugi_2026-06.log.gz"],
        "the 31st of August is the first day kept of thirty"
    );
    assert!(retention::preview(&doomed).contains("1 file"), "{doomed:?}");

    let gone = retention::prune(&root, "Nisugi", 30, "2026-09-29").expect("prune");
    assert_eq!(gone.removed, doomed, "what was shown is what went");
    assert!(gone.skipped.is_empty());
    assert_eq!(
        reader::days(&root, "Nisugi").expect("days"),
        ["2026-09-28", "2026-08-31"]
    );
    assert!(
        retention::prune(&root, "Nisugi", 0, "2026-09-29")
            .expect("forever")
            .removed
            .is_empty()
    );
}

#[test]
fn an_archive_goes_only_when_every_day_in_it_is_old_enough() {
    let root = temp_dir("whole");
    file(&root, "2026-08-01", &[("main", "early")]).expect("write");
    file(&root, "2026-08-30", &[("main", "late")]).expect("write");
    archive::sweep(
        &root,
        "Nisugi",
        Archive::Monthly,
        eastern::midnight((2026, 9, 2)),
    )
    .expect("sweep");

    // Keeping 30 days on the 29th keeps the 31st of August on: the archive's
    // newest day, the 30th, is older, so it goes whole.
    assert_eq!(
        retention::doomed(&root, "Nisugi", 30, "2026-09-29")
            .expect("preview")
            .len(),
        1
    );
    // Keeping 31 keeps the 30th, so none of August's archive goes.
    assert!(
        retention::doomed(&root, "Nisugi", 31, "2026-09-29")
            .expect("preview")
            .is_empty()
    );
}

#[test]
fn an_export_writes_the_days_and_tags_asked_for_with_each_lines_day() {
    let root = temp_dir("export");
    file(
        &root,
        "2026-09-26",
        &[("main", "a rock"), ("thoughts", "hello all")],
    )
    .expect("write");
    file(
        &root,
        "2026-09-26_2026-09-27",
        &[("main/combat", "you swing")],
    )
    .expect("write");
    file(&root, "2026-09-28", &[("main", "outside the range")]).expect("write");

    let out = reader::export_path(&root, "Nisugi", ("2026-09-26", "2026-09-27"));
    let done = reader::export(
        &root,
        "Nisugi",
        ("2026-09-26", "2026-09-27"),
        (&Streams::only(["main"]), None),
        reader::Parts::default(),
        &out,
    )
    .expect("export");
    assert_eq!((done.lines, done.days), (2, 1));
    assert_eq!(
        fs::read_to_string(&out).expect("the file"),
        "2026-09-26 12:00:00.000 [main] a rock\n2026-09-26 12:00:00.000 [main/combat] you swing\n"
    );
    assert!(
        out.starts_with(writer::dir(&root, "Nisugi").join("exports")),
        "{}",
        out.display()
    );
    // An export is not read back as a day of the log.
    assert_eq!(reader::days(&root, "Nisugi").expect("days").len(), 2);
}

/// An export writes the parts of each line asked for: without its time,
/// without its tag, a command's sender alone or its tag without it.
#[test]
fn an_export_leaves_out_the_parts_of_a_line_not_asked_for() {
    let root = temp_dir("export-parts");
    file(
        &root,
        "2026-09-26",
        &[("main", "a rock"), ("cmd/lich", "stand"), ("cmd", "look")],
    )
    .expect("write");
    let out = reader::export_path(&root, "Nisugi", ("2026-09-26", "2026-09-26"));
    let written = |parts: reader::Parts| {
        reader::export(
            &root,
            "Nisugi",
            ("2026-09-26", "2026-09-26"),
            (&Streams::all(), None),
            parts,
            &out,
        )
        .expect("export");
        fs::read_to_string(&out).expect("the file")
    };
    let parts = |time, tag, sender| reader::Parts { time, tag, sender };
    assert_eq!(
        written(parts(false, true, true)),
        "[main] a rock\n[cmd/lich] stand\n[cmd] look\n"
    );
    assert_eq!(
        written(parts(false, true, false)),
        "[main] a rock\n[cmd] stand\n[cmd] look\n"
    );
    assert_eq!(
        written(parts(false, false, true)),
        "a rock\n[lich] stand\nlook\n"
    );
    assert_eq!(
        written(parts(true, false, false)),
        "2026-09-26 12:00:00.000 a rock\n2026-09-26 12:00:00.000 stand\n\
         2026-09-26 12:00:00.000 look\n"
    );
    let _ = fs::remove_dir_all(&root);
}

/// One name on two games is two logs: each kept in its game's folder, and
/// one's retention never reaches the other's days.
#[test]
fn the_same_name_on_two_games_keeps_two_logs() {
    let root = temp_dir("two-games");
    for who in ["GS3:Nisugi", "GST:Nisugi"] {
        let path = writer::day_path(&root, who, "2026-09-01");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "[12:00:00.000][main] old\n").unwrap();
    }
    assert_ne!(
        writer::dir(&root, "GS3:Nisugi"),
        writer::dir(&root, "GST:Nisugi")
    );
    retention::prune(&root, "GST:Nisugi", 7, "2026-09-29").unwrap();
    assert!(
        writer::day_path(&root, "GS3:Nisugi", "2026-09-01").exists(),
        "Prime's kept"
    );
    assert!(
        !writer::day_path(&root, "GST:Nisugi", "2026-09-01").exists(),
        "Test's pruned"
    );
    let _ = fs::remove_dir_all(&root);
}

/// A log kept before games were told apart -- under the name alone -- is
/// moved to Prime's folder; another game's character is told where it is.
#[test]
fn a_log_kept_by_name_alone_moves_to_primes_folder() {
    let root = temp_dir("adopt");
    file(&root, "2026-09-01", &[("main", "kept")]).unwrap();
    assert_eq!(
        writer::adopt_unscoped(&root, "GST:Nisugi").unwrap(),
        Adopted::LeftForPrime(writer::dir(&root, "Nisugi")),
        "not Test's"
    );
    assert_eq!(
        writer::adopt_unscoped(&root, "GS3:Nisugi").unwrap(),
        Adopted::Moved(1)
    );
    assert!(writer::day_path(&root, "GS3:Nisugi", "2026-09-01").exists());
    assert!(!writer::dir(&root, "Nisugi").exists());
    assert_eq!(
        writer::adopt_unscoped(&root, "GS3:Nisugi").unwrap(),
        Adopted::Nothing,
        "nothing left to move"
    );
    let _ = fs::remove_dir_all(&root);
}

/// A move that did not happen -- Prime's folder made since, by the writer --
/// is made the next time, file by file, and none written over.
#[test]
fn a_move_left_undone_is_finished_later_without_writing_over() {
    let root = temp_dir("adopt-later");
    file(&root, "2026-09-01", &[("main", "old")]).unwrap();
    file(&root, "2026-09-02", &[("main", "old twin")]).unwrap();
    let prime = writer::dir(&root, "GS3:Nisugi");
    fs::create_dir_all(&prime).unwrap();
    let twin = writer::day_path(&root, "GS3:Nisugi", "2026-09-02");
    fs::write(&twin, "[12:00:00.000][main] new\n").unwrap();
    assert_eq!(
        writer::adopt_unscoped(&root, "GS3:Nisugi").unwrap(),
        Adopted::Moved(1)
    );
    assert!(writer::day_path(&root, "GS3:Nisugi", "2026-09-01").exists());
    let kept = fs::read_to_string(&twin).unwrap();
    let left = writer::dir(&root, "Nisugi").exists();
    let _ = fs::remove_dir_all(&root);
    assert!(kept.contains("new"), "not written over");
    assert!(left, "the old twin stays where it was");
}

/// One archive that cannot be read does not stop the rest: the old day is
/// removed all the same, and the archive is named as left alone.
#[test]
fn an_unreadable_archive_does_not_stop_the_pruning() {
    let root = temp_dir("unreadable");
    file(&root, "2026-06-10", &[("main", "june")]).expect("write");
    let broken = archive::path(&root, "Nisugi", "2026-05");
    fs::write(&broken, b"not a gzip archive").expect("write");
    let pruned = retention::prune(&root, "Nisugi", 30, "2026-09-29").expect("pruned");
    let removed: Vec<&str> = pruned.removed.iter().map(|d| d.newest.as_str()).collect();
    let skipped = pruned.skipped.clone();
    let june_left = writer::days(&root, "Nisugi").expect("list").len();
    let _ = fs::remove_dir_all(&root);
    assert_eq!(removed, ["2026-06-10"]);
    assert_eq!(june_left, 0);
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert!(skipped[0].contains("2026-05"), "{skipped:?}");
}

/// Exports of the same days to the same file, asked at once -- the button
/// pressed twice -- each finish, none stepping on another's half-written
/// file.
#[test]
fn exports_asked_at_once_each_finish() {
    let root = temp_dir("exports-at-once");
    for day in 1..=9 {
        file(
            &root,
            &format!("2026-09-0{day}"),
            &[("main", "a line of the day")],
        )
        .unwrap();
    }
    let out = root.join("export.log");
    let mut failed = Vec::new();
    for _ in 0..10 {
        let done: Vec<_> = std::thread::scope(|scope| {
            let runs: Vec<_> = (0..6)
                .map(|_| {
                    scope.spawn(|| {
                        reader::export(
                            &root,
                            "Nisugi",
                            ("2026-09-01", "2026-09-09"),
                            (&Streams::all(), None),
                            reader::Parts::default(),
                            &out,
                        )
                    })
                })
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        failed.extend(
            done.into_iter()
                .filter_map(Result::err)
                .map(|e| e.to_string()),
        );
    }
    let written = fs::read_to_string(&out).unwrap_or_default();
    let _ = fs::remove_dir_all(&root);
    assert!(failed.is_empty(), "{failed:?}");
    assert_eq!(written.lines().count(), 9);
}
