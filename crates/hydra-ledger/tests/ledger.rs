//! The ledger opened, written and read back, on a file of the test's own.

use hydra_ledger::{Ledger, Pulse, Row, Snapshot, SnapshotKind, Source, Stamp, Who};

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("hydra-ledger-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }

    fn file(&self) -> std::path::PathBuf {
        Ledger::path_in(&self.0)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn who() -> Who {
    Who::new("prime", "Nisugi")
}

fn pulse(at: i64, exp: u64, gained: i64, source: Source) -> Pulse {
    Pulse {
        who: who(),
        stamp: Stamp {
            at,
            game_time: Some(1000),
        },
        exp,
        axp: 5438,
        exp_gained: gained,
        axp_gained: 0,
        instant: 0,
        fxp: Some(1077),
        fxp_max: Some(1077),
        until_next: Some(1543),
        lumnis: Some(3),
        rpa: Some("2".into()),
        fashlonae: None,
        mind_percent: Some(100),
        mind_text: Some("must rest".into()),
        source,
    }
}

#[test]
fn opening_creates_the_folder_and_the_schema_once() {
    let scratch = Scratch::new("open");
    let ledger = Ledger::open(scratch.file()).unwrap();
    assert_eq!(ledger.version().unwrap(), 1);
    // Opening again finds the version and applies nothing.
    let again = Ledger::open(scratch.file()).unwrap();
    assert_eq!(again.version().unwrap(), 1);
}

#[tokio::test]
async fn rows_written_come_back_in_order_and_by_character() {
    let scratch = Scratch::new("rows");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let writer = ledger.writer().unwrap();

    writer
        .record(Row::Pulse(pulse(100, 53_915_957, 0, Source::Normal)))
        .await
        .unwrap();
    writer
        .record(Row::Pulse(pulse(130, 53_916_020, 63, Source::Normal)))
        .await
        .unwrap();
    writer
        .record(Row::Pulse(pulse(160, 53_917_020, 1000, Source::Bounty)))
        .await
        .unwrap();
    let mut other = pulse(140, 1, 1, Source::Normal);
    other.who = Who::new("prime", "Zoleta");
    writer.record(Row::Pulse(other)).await.unwrap();
    writer
        .record(Row::Snapshot(Snapshot {
            who: who(),
            stamp: Stamp {
                at: 150,
                game_time: None,
            },
            kind: SnapshotKind::Favor,
            name: None,
            value: Some(12_345),
            weekly: None,
            total: None,
        }))
        .await
        .unwrap();
    writer.flush().await.unwrap();

    let reader = ledger.reader().unwrap();
    let all = reader.pulses(&who(), 0, i64::MAX).unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0], pulse(100, 53_915_957, 0, Source::Normal));
    assert_eq!(all[2].source, Source::Bounty);

    let window = reader.pulses(&who(), 130, 160).unwrap();
    assert_eq!(window.len(), 1);
    assert_eq!(window[0].exp_gained, 63);

    let last = reader.last_pulses(&who(), 2).unwrap();
    assert_eq!(
        last.iter().map(|p| p.stamp.at).collect::<Vec<_>>(),
        [160, 130]
    );

    let favor = reader
        .snapshots(&who(), SnapshotKind::Favor, 0, i64::MAX)
        .unwrap();
    assert_eq!(favor.len(), 1);
    assert_eq!(favor[0].value, Some(12_345));
    assert!(
        reader
            .snapshots(&who(), SnapshotKind::Resource, 0, i64::MAX)
            .unwrap()
            .is_empty()
    );

    let names = reader.characters().unwrap();
    assert_eq!(names, [who(), Who::new("prime", "Zoleta")]);
}

#[tokio::test]
async fn a_reader_sees_the_writer_s_rows_while_it_keeps_writing() {
    let scratch = Scratch::new("wal");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let writer = ledger.writer().unwrap();
    let reader = ledger.reader().unwrap();

    writer
        .record(Row::Pulse(pulse(1, 10, 0, Source::Normal)))
        .await
        .unwrap();
    writer.flush().await.unwrap();
    assert_eq!(reader.pulses(&who(), 0, i64::MAX).unwrap().len(), 1);

    writer
        .record(Row::Pulse(pulse(2, 20, 10, Source::Normal)))
        .await
        .unwrap();
    writer.flush().await.unwrap();
    assert_eq!(reader.pulses(&who(), 0, i64::MAX).unwrap().len(), 2);
}

/// A name is made once, on first sight, and its id is stable; a file at a
/// schema this Hydra does not know is refused rather than read wrong.
#[test]
fn names_are_kept_once_and_an_unknown_schema_is_refused() {
    let scratch = Scratch::new("names");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let conn = ledger.writing().unwrap();
    let first = hydra_ledger::name_id(&conn, "flare", "barkskin", None, None).unwrap();
    let again = hydra_ledger::name_id(&conn, "flare", "barkskin", None, None).unwrap();
    let other = hydra_ledger::name_id(&conn, "property", "Mirror Image", None, Some("mirrorimage"))
        .unwrap();
    assert_eq!(first, again);
    assert_ne!(first, other);
    let mnemonic: String = conn
        .query_row("SELECT mnemonic FROM names WHERE id = ?1", [other], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(mnemonic, "mirrorimage");
    conn.pragma_update(None, "user_version", 99).unwrap();
    drop(conn);
    let err = Ledger::open(scratch.file()).expect_err("refused");
    assert!(err.to_string().contains("schema 99"), "{err}");
}
