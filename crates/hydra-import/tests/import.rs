//! A recording cut from a fixture, imported twice: once in, once refused.
#![expect(
    clippy::expect_used,
    reason = "a test's own setup failing fails the test, as a test does"
)]

use hydra_ledger::{Ledger, Who};

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fixture as a recording: the login burst's game named, then the hunt.
fn recording(dir: &std::path::Path, name: &str, fixture: &str) -> std::path::PathBuf {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hydra-model/tests/fixtures/"
    );
    let mut bytes = b"<settingsInfo instance='GS3' crc='1'/>\n".to_vec();
    bytes.extend(std::fs::read(format!("{path}{fixture}")).expect("the fixture"));
    let file = dir.join(name);
    std::fs::write(&file, bytes).expect("written");
    file
}

fn count(ledger: &Ledger, sql: &str) -> i64 {
    ledger
        .reader()
        .expect("a reader")
        .connection()
        .query_row(sql, [], |r| r.get(0))
        .expect("counted")
}

#[tokio::test]
async fn a_session_is_imported_once_and_refused_after() {
    let dir = std::env::temp_dir().join(format!("hydra-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("logs")).expect("folders");
    let _scratch = Scratch(dir.clone());
    recording(
        &dir.join("logs"),
        "GS3_Nisugi-2026-10-01_10-00-00-000.bytes",
        "smithy_kill.xml",
    );
    recording(
        &dir.join("logs"),
        "Nisugi-2026-10-02_10-00-00-000.bytes",
        "arch_kill.xml",
    );
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");

    let mut said = Vec::new();
    let summary = hydra_import::import_into(
        &ledger,
        &[dir.join("logs").display().to_string()],
        &mut |line| said.push(line),
    )
    .await
    .expect("imported");
    assert_eq!(summary.sessions, 2, "{said:?}");
    assert_eq!(summary.refused, 0, "{said:?}");
    assert_eq!(summary.hunts, 2, "{said:?}");
    assert_eq!(
        count(
            &ledger,
            "SELECT COUNT(*) FROM hunts WHERE ended_at IS NOT NULL"
        ),
        2
    );
    assert_eq!(count(&ledger, "SELECT COUNT(*) FROM imports"), 2);
    let who = Who::new("Prime", "Nisugi");
    assert!(
        ledger
            .reader()
            .expect("a reader")
            .imported(&who, "2026-10-02_10-00-00")
            .expect("asked"),
        "the old-style name read its game from the burst"
    );

    // Again: both known by their stamps, nothing added.
    let mut said = Vec::new();
    let summary = hydra_import::import_into(
        &ledger,
        &[dir.join("logs").display().to_string()],
        &mut |line| said.push(line),
    )
    .await
    .expect("imported");
    assert_eq!(summary.sessions, 0, "{said:?}");
    assert_eq!(summary.refused, 2, "{said:?}");
    assert_eq!(count(&ledger, "SELECT COUNT(*) FROM hunts"), 2);
    assert!(
        said.iter().all(|l| l.contains("imported before")),
        "{said:?}"
    );

    // A copy under another stamp spans the same time: a hunt on file refuses it.
    recording(
        &dir.join("logs"),
        "GS3_Nisugi-2026-10-03_10-00-00-000.bytes",
        "smithy_kill.xml",
    );
    let mut said = Vec::new();
    let summary = hydra_import::import_into(
        &ledger,
        &[dir.join("logs").display().to_string()],
        &mut |line| said.push(line),
    )
    .await
    .expect("imported");
    assert_eq!(summary.sessions, 0, "{said:?}");
    assert!(
        said.iter().any(|l| l.contains("spans the same time")),
        "{said:?}"
    );
    assert_eq!(count(&ledger, "SELECT COUNT(*) FROM hunts"), 2);
}
