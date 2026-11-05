//! The ledger opened, written and read back, on a file of the test's own.

use hydra_ledger::{
    Ledger, Pulse, Row, Snapshot, SnapshotKind, Source, Stamp, Transaction, TransactionKind, Who,
};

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
    assert_eq!(ledger.version().unwrap(), 14);
    // Opening again finds the version and applies nothing.
    let again = Ledger::open(scratch.file()).unwrap();
    assert_eq!(again.version().unwrap(), 14);
}

#[tokio::test]
async fn transactions_sum_by_day_and_kind() {
    let scratch = Scratch::new("transactions");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let writer = ledger.writer().unwrap();
    let who = Who::new("prime", "Nisugi");
    let row = |day: &str, kind: TransactionKind, amount: i64| {
        Row::Transaction(Transaction {
            who: who.clone(),
            stamp: Stamp {
                at: 1_760_000_001,
                game_time: None,
            },
            day: day.to_owned(),
            kind,
            amount,
            party: None,
            found_by: None,
            line: "a line".to_owned(),
        })
    };
    for r in [
        row("2026-10-28", TransactionKind::Deposit, 10_000),
        row("2026-10-28", TransactionKind::Deposit, 5_000),
        row("2026-10-28", TransactionKind::Withdrawal, 2_500),
        row("2026-10-27", TransactionKind::Bounty, 1609),
    ] {
        writer.record(r).await.unwrap();
    }
    writer.flush().await.unwrap();
    let reader = ledger.reader().unwrap();
    let sums = reader.transaction_sums(&who, "2026-10-28").unwrap();
    assert_eq!(
        sums,
        vec![
            (TransactionKind::Deposit, 15_000),
            (TransactionKind::Withdrawal, 2_500)
        ]
    );
    let everyone = reader.transaction_sums_everyone("2026-10-27").unwrap();
    assert_eq!(
        everyone,
        vec![(who.clone(), vec![(TransactionKind::Bounty, 1609)])]
    );
    let recent = reader.transactions(&who, 2).unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].kind, TransactionKind::Bounty);
    assert_eq!(recent[1].amount, 2_500);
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

fn reward(day: &str, at: i64, reward: &str) -> hydra_ledger::Reward {
    hydra_ledger::Reward {
        who: who(),
        stamp: Stamp {
            at,
            game_time: None,
        },
        day: day.to_owned(),
        streak: Some(2),
        bridges: None,
        reward: reward.to_owned(),
        thanks: "Thank you for logging into GemStone IV for 2 consecutive days!".to_owned(),
        line: format!("You have earned the following reward: {reward}!"),
    }
}

#[tokio::test]
async fn a_day_noted_as_given_before_is_replaced_by_the_real_reward_never_the_reverse() {
    let scratch = Scratch::new("given-before");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let writer = ledger.writer().unwrap();
    let note = |day: &str| {
        let mut row = reward(day, 50, "");
        row.streak = None;
        row.thanks = String::new();
        row.line = String::new();
        row
    };
    // Noted twice, kept once: a note replaces nothing.
    for row in [note("2026-10-12"), note("2026-10-12")] {
        writer.record(Row::Reward(row)).await.unwrap();
    }
    // The real reward takes the note's place.
    writer
        .record(Row::Reward(reward("2026-10-12", 100, "500 fame")))
        .await
        .unwrap();
    // A note after the real thing changes nothing.
    writer
        .record(Row::Reward(note("2026-10-12")))
        .await
        .unwrap();
    writer.flush().await.unwrap();
    let rewards = ledger.reader().unwrap().rewards(&who(), 10).unwrap();
    assert_eq!(rewards.len(), 1);
    assert_eq!(rewards[0].reward, "500 fame");
    assert_eq!(rewards[0].stamp.at, 100);
    assert_eq!(rewards[0].streak, Some(2));
}

#[tokio::test]
async fn a_day_s_reward_is_kept_once_and_read_back_newest_first() {
    let scratch = Scratch::new("rewards");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let writer = ledger.writer().unwrap();
    for row in [
        reward("2026-10-12", 100, "500 fame"),
        reward("2026-10-13", 200, "1 Random Magical Crystal"),
        // The same day heard again: let go.
        reward("2026-10-13", 300, "1 Random Magical Crystal"),
    ] {
        writer.record(Row::Reward(row)).await.unwrap();
    }
    writer.flush().await.unwrap();
    let reader = ledger.reader().unwrap();
    let rewards = reader.rewards(&who(), 10).unwrap();
    assert_eq!(rewards.len(), 2);
    assert_eq!(rewards[0].day, "2026-10-13");
    assert_eq!(rewards[0].stamp.at, 200, "the first hearing stays");
    assert!(reader.has_reward_on(&who(), "2026-10-12").unwrap());
    assert!(!reader.has_reward_on(&who(), "2026-10-14").unwrap());
    assert_eq!(reader.latest_rewards().unwrap().len(), 1);
}

#[tokio::test]
async fn store_visits_are_read_back_newest_per_account() {
    use hydra_ledger::StoreVisit;
    let scratch = Scratch::new("store");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let writer = ledger.writer().unwrap();
    let visit = |at: i64, claimed: bool, next_at: Option<i64>| StoreVisit {
        account: "nisugi".to_owned(),
        game: "GS".to_owned(),
        at,
        claimed,
        message: "m".to_owned(),
        balance: "1,250".to_owned(),
        next_at,
    };
    for row in [
        visit(100, true, Some(900)),
        visit(200, false, Some(900)),
        StoreVisit {
            game: "DR".to_owned(),
            ..visit(150, false, None)
        },
    ] {
        writer.record(Row::Store(row)).await.unwrap();
    }
    writer.flush().await.unwrap();
    let reader = ledger.reader().unwrap();
    let latest = reader.latest_store_visits().unwrap();
    assert_eq!(
        latest
            .iter()
            .map(|v| (v.game.as_str(), v.at))
            .collect::<Vec<_>>(),
        [("DR", 150), ("GS", 200)]
    );
    let claims = reader.latest_store_claims().unwrap();
    assert_eq!(claims.len(), 1);
    assert_eq!(claims[0].at, 100);
}

/// A file a build between releases stamped at the current version while
/// numbering its migrations differently has a table missing that the
/// stamp says it has: made at the next open, empty, the rows the file
/// holds left as they are.
#[test]
fn a_table_the_version_says_is_there_but_is_not_is_made_at_open() {
    let scratch = Scratch::new("repair");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let conn = ledger.writing().unwrap();
    let kept = hydra_ledger::name_id(&conn, "flare", "barkskin", None, None).unwrap();
    conn.execute_batch("DROP TABLE transactions; DROP TABLE carried;")
        .unwrap();
    drop(conn);
    drop(ledger);

    let ledger = Ledger::open(scratch.file()).expect("opened, the tables made");
    let conn = ledger.writing().unwrap();
    let columns: Vec<String> = conn
        .prepare("PRAGMA table_info(transactions)")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(columns.iter().any(|c| c == "party"), "{columns:?}");
    assert!(columns.iter().any(|c| c == "found_by"), "{columns:?}");
    let carried: i64 = conn
        .query_row("SELECT COUNT(*) FROM carried", [], |r| r.get(0))
        .unwrap();
    assert_eq!(carried, 0);
    let again = hydra_ledger::name_id(&conn, "flare", "barkskin", None, None).unwrap();
    assert_eq!(kept, again, "the rows the file held are as they were");
}

/// A transactions table an earlier shape made, without the columns the
/// later migration added, gets them at open.
#[test]
fn a_column_the_version_says_is_there_but_is_not_is_added_at_open() {
    let scratch = Scratch::new("repair-column");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let conn = ledger.writing().unwrap();
    conn.execute_batch(
        "DROP TABLE transactions;
         CREATE TABLE transactions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at INTEGER NOT NULL,
            game_time INTEGER,
            instance TEXT NOT NULL,
            character TEXT NOT NULL,
            day TEXT NOT NULL,
            kind TEXT NOT NULL,
            amount INTEGER NOT NULL,
            line TEXT NOT NULL
         );",
    )
    .unwrap();
    drop(conn);
    drop(ledger);

    let ledger = Ledger::open(scratch.file()).expect("opened, the columns added");
    let conn = ledger.writing().unwrap();
    let columns: Vec<String> = conn
        .prepare("PRAGMA table_info(transactions)")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(columns.iter().any(|c| c == "party"), "{columns:?}");
    assert!(columns.iter().any(|c| c == "found_by"), "{columns:?}");
}

/// A file stamped at a version from before `transactions` was made, by a
/// build between releases that numbered its schema differently, opens: the
/// table is made before the migration that would widen it runs.
#[test]
fn a_file_stamped_before_a_table_it_lacks_opens_and_gets_it() {
    let scratch = Scratch::new("repair-before-migrate");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let conn = ledger.writing().unwrap();
    let kept = hydra_ledger::name_id(&conn, "flare", "barkskin", None, None).unwrap();
    conn.execute_batch(
        "DROP TABLE transactions; DROP TABLE items; DROP TABLE item_ids;
         DROP TABLE loot_events; DROP TABLE character_facts; DROP TABLE carried;
         PRAGMA user_version = 4;",
    )
    .unwrap();
    drop(conn);
    drop(ledger);

    let ledger = Ledger::open(scratch.file()).expect("opened, the tables made");
    let conn = ledger.writing().unwrap();
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 14);
    for table in [
        "transactions",
        "items",
        "item_ids",
        "loot_events",
        "character_facts",
        "carried",
    ] {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let columns: Vec<String> = conn
        .prepare("PRAGMA table_info(loot_events)")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for column in ["bonus", "town", "shop_kind", "room", "note"] {
        assert!(columns.iter().any(|c| c == column), "{columns:?}");
    }
    let again = hydra_ledger::name_id(&conn, "flare", "barkskin", None, None).unwrap();
    assert_eq!(kept, again, "the rows the file held are as they were");
}

/// A file whose combat tables are as the first builds made them, `flares`
/// a table of names and no `names` table, opens with every row kept: the
/// flares under their ids, so the hits still point at them, and the
/// `flares` view saying each name. The migrations then run over the rows
/// as over any file's: a burn with no flare of ours before it on the
/// creature stops being ours.
#[test]
fn early_combat_tables_are_brought_to_the_settled_shape_with_their_rows() {
    let scratch = Scratch::new("early-combat");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let conn = ledger.writing().unwrap();
    conn.execute_batch(
        "DROP VIEW flares; DROP VIEW hunt_gemstones;
         DROP TABLE hits; DROP TABLE statuses; DROP TABLE resolutions; DROP TABLE flare_rows;
         DROP TABLE attacks; DROP TABLE creatures; DROP TABLE hunts;
         DROP TABLE gemstone_rows; DROP TABLE hunt_effects; DROP TABLE hunt_gear;
         DROP TABLE names;",
    )
    .unwrap();
    conn.execute_batch(include_str!("early_combat.sql"))
        .unwrap();
    conn.execute_batch(
        "INSERT INTO hunts (id, instance, character, started_at) VALUES (1, 'prime', 'Rysk', 100);
         INSERT INTO creatures (id, hunt_id, noun, name) VALUES (1, 1, 'warg', 'a warg');
         INSERT INTO attacks (id, hunt_id, seq, occurred_at, name, target_kind, aimed, ambush,
             inbound, orphan, foreign_caster, unowned, ours, creature_id)
             VALUES (7, 1, 1, 101, 'attack', 'creature', 0, 0, 0, 0, 0, 0, 1, 1);
         INSERT INTO flares (id, attack_id, seq, name, damaging, creature_id, ours)
             VALUES (3, 7, 1, 'minorfire906_burn', 1, 1, 1), (4, 7, 2, 'vulnerability', 0, 1, 1),
                    (5, 7, 3, 'minorfire906_burn', 1, 1, 1);
         INSERT INTO hits (id, attack_id, flare_id, hunt_id, creature_id, seq, damage, fatal, amputated)
             VALUES (1, 7, 3, 1, 1, 1, 12, 0, 0), (2, 7, NULL, 1, 1, 2, 30, 0, 0);
         PRAGMA user_version = 8;",
    )
    .unwrap();
    drop(conn);
    drop(ledger);

    let ledger = Ledger::open(scratch.file()).expect("opened, the tables converted");
    let conn = ledger.writing().unwrap();
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 14);
    let names: Vec<(String, String)> = conn
        .prepare("SELECT kind, name FROM names ORDER BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        names,
        vec![
            ("flare".to_owned(), "minorfire906_burn".to_owned()),
            ("flare".to_owned(), "vulnerability".to_owned())
        ]
    );
    let flares: Vec<(i64, String, i64)> = conn
        .prepare("SELECT id, name, ours FROM flares ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(
        flares,
        vec![
            (3, "minorfire906_burn".to_owned(), 0),
            (4, "vulnerability".to_owned(), 1),
            (5, "minorfire906_burn".to_owned(), 0)
        ]
    );
    let hit_flare: String = conn
        .query_row(
            "SELECT f.name FROM hits h JOIN flares f ON f.id = h.flare_id WHERE h.id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hit_flare, "minorfire906_burn");
    let hits: i64 = conn
        .query_row("SELECT SUM(damage) FROM hits", [], |r| r.get(0))
        .unwrap();
    assert_eq!(hits, 42);
    for table in [
        "gemstone_rows",
        "hunt_effects",
        "hunt_gear",
        "hunt_gemstones",
    ] {
        let n: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let round: Option<i64> = conn
        .query_row("SELECT round FROM attacks WHERE id = 7", [], |r| r.get(0))
        .unwrap();
    assert_eq!(round, None);
}

#[tokio::test]
async fn enhancive_readings_come_back_oldest_first() {
    use hydra_ledger::{EnhanciveEvent, EnhanciveReading};
    let scratch = Scratch::new("enhancives");
    let ledger = Ledger::open(scratch.file()).unwrap();
    let writer = ledger.writer().unwrap();
    let who = Who::new("prime", "Nisugi");
    let reading = |at: i64, current: i64, event: EnhanciveEvent| {
        Row::Enhancive(Box::new(EnhanciveReading {
            who: who.clone(),
            stamp: Stamp {
                at,
                game_time: None,
            },
            name: "a scorched glowbark long bow".to_owned(),
            noun: Some("bow".to_owned()),
            place: "worn".to_owned(),
            current: Some(current),
            max: Some(11),
            expires_at: None,
            expires_said: None,
            active: Some(true),
            event,
        }))
    };
    for r in [
        reading(1_760_000_001, 6, EnhanciveEvent::Seen),
        reading(1_760_003_601, 5, EnhanciveEvent::Lost),
    ] {
        writer.record(r).await.unwrap();
    }
    writer.flush().await.unwrap();
    let reader = ledger.reader().unwrap();
    let rows = reader.enhancive_readings(&who).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].event, EnhanciveEvent::Seen);
    assert_eq!(rows[1].event, EnhanciveEvent::Lost);
    assert_eq!(rows[1].current, Some(5));
    assert_eq!(rows[1].noun.as_deref(), Some("bow"));
    assert_eq!(rows[1].active, Some(true));
    assert!(
        reader
            .enhancive_readings(&Who::new("prime", "Ashryn"))
            .unwrap()
            .is_empty()
    );
}
