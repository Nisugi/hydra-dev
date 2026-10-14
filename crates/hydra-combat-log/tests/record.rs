//! A hunt replayed from a fixture into a ledger of the test's own: the
//! rows it leaves.
#![expect(
    clippy::expect_used,
    reason = "a test's own setup failing fails the test, as a test does"
)]

use std::sync::Arc;

use hydra_combat_log::Recorder;
use hydra_ledger::{Ledger, Who};
use hydra_model::GameState;
use hydra_model::crit::CritTables;
use hydra_protocol::{Frame, Parser};

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn who() -> Who {
    Who::new("prime", "Nisugi")
}

/// A fixture through the parser and the model, each closed chunk's facts
/// into the recorder as the session would hand them.
fn replay(recorder: &mut Recorder, fixture: &str) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hydra-model/tests/fixtures/"
    );
    let wire = std::fs::read(format!("{path}{fixture}")).expect("the fixture");
    let tables = Arc::new(CritTables::load().expect("crit tables"));
    let mut state = GameState::default();
    state.combat_mut().set_crit_tables(tables);
    let mut parser = Parser::new();
    for frame in parser.push_bytes(&wire) {
        let prompt = matches!(frame, Frame::Prompt { .. });
        state.apply(&frame);
        if prompt {
            for facts in state.combat_mut().take_facts() {
                recorder.record(&facts, 1_000_000).expect("recorded");
            }
        }
    }
}

fn count(ledger: &Ledger, sql: &str) -> i64 {
    ledger
        .reader()
        .expect("a reader")
        .connection()
        .query_row(sql, [], |r| r.get(0))
        .expect("counted")
}

#[test]
fn a_kill_replayed_leaves_a_hunt_with_its_creature_killed() {
    let dir = std::env::temp_dir().join(format!("hydra-combat-log-kill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
    replay(&mut recorder, "smithy_kill.xml");
    let hunt = recorder.hunt().expect("a hunt open");
    assert_eq!(recorder.close().expect("closed"), Some(hunt));

    assert_eq!(
        count(
            &ledger,
            "SELECT COUNT(*) FROM hunts WHERE ended_at IS NOT NULL"
        ),
        1
    );
    let attacks = count(&ledger, "SELECT COUNT(*) FROM attacks WHERE ours = 1");
    assert!(attacks > 0, "own attacks recorded");
    let hits = count(&ledger, "SELECT COUNT(*) FROM hits WHERE damage > 0");
    assert!(hits > 0, "damage recorded");
    let killed = count(
        &ledger,
        "SELECT COUNT(*) FROM creatures WHERE killed_at IS NOT NULL AND kill_credit = 'crit'",
    );
    assert_eq!(killed, 1, "one creature killed by a fatal crit");
    let credited = count(
        &ledger,
        "SELECT COUNT(*) FROM creatures c JOIN attacks a ON a.id = c.killed_by_attack_id
         WHERE c.killed_at IS NOT NULL AND a.ours = 1",
    );
    assert_eq!(credited, 1, "the kill is ours");
    let rooted = count(
        &ledger,
        "SELECT COUNT(*) FROM attacks WHERE root_attack_id IS NULL",
    );
    assert_eq!(rooted, 0, "every attack has a root");
}

#[test]
fn a_long_gap_closes_the_hunt_and_opens_another() {
    let dir = std::env::temp_dir().join(format!("hydra-combat-log-gap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
    replay(&mut recorder, "smithy_kill.xml");
    let first = recorder.hunt().expect("a hunt");
    // Nothing for ten minutes: the tick closes it, at its last event.
    assert_eq!(
        recorder.check_idle(i64::MAX / 2).expect("checked"),
        Some(first)
    );
    assert_eq!(recorder.hunt(), None);
    replay(&mut recorder, "arch_kill.xml");
    let second = recorder.hunt().expect("a second hunt");
    assert_ne!(first, second);
    assert_eq!(count(&ledger, "SELECT COUNT(*) FROM hunts"), 2);
}

/// Every report runs over the replayed hunt without an error: the SQL is
/// sound against the schema, whatever the rows say.
// One ask per report, listed in full so a new report is added here too.
#[allow(clippy::too_many_lines)]
#[test]
fn every_report_answers_over_a_replayed_hunt() {
    use hydra_combat_log::analytics::Kind;
    use hydra_combat_log::report::Scope;
    use hydra_combat_log::{Asked, answer};
    let dir = std::env::temp_dir().join(format!("hydra-combat-log-reports-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
    replay(&mut recorder, "smithy_kill.xml");
    recorder.check_idle(i64::MAX / 2).expect("closed");
    replay(&mut recorder, "arch_kill.xml");
    recorder.close().expect("closed");
    let noun: String = ledger
        .reader()
        .expect("a reader")
        .connection()
        .query_row(
            "SELECT noun FROM creatures WHERE killed_at IS NOT NULL LIMIT 1",
            [],
            |r| r.get(0),
        )
        .expect("a killed creature's noun");
    let asked = [
        Asked::Help,
        Asked::Session {
            id: None,
            full: false,
        },
        Asked::Session {
            id: Some(1),
            full: true,
        },
        Asked::Session {
            id: Some(99),
            full: false,
        },
        Asked::Sessions(10),
        Asked::Aggregate(Scope::All),
        Asked::Aggregate(Scope::Last(2)),
        Asked::Abilities(Scope::Latest),
        Asked::Abilities(Scope::All),
        Asked::RecentAttacks(20),
        Asked::AttackById(1),
        Asked::AttackById(9999),
        Asked::AttackByName(None, None),
        Asked::AttackByName(Some("unknown".into()), None),
        Asked::RecentCreatures(20),
        Asked::Creature {
            arg: None,
            idx: None,
            full: false,
            all: false,
        },
        Asked::Creature {
            arg: Some(noun.clone()),
            idx: None,
            full: false,
            all: true,
        },
        Asked::Creature {
            arg: Some(noun.clone()),
            idx: Some(1),
            full: true,
            all: false,
        },
        Asked::Creature {
            arg: Some("nothing".into()),
            idx: None,
            full: false,
            all: false,
        },
        Asked::Tree(1),
        Asked::Flare(None),
        Asked::Flare(Some("nothing".into())),
        Asked::Defense(None),
        Asked::Defense(Some(noun.clone())),
        Asked::Hp(None),
        Asked::Hp(Some(noun.clone())),
        Asked::Hp(Some("1".into())),
        Asked::Analytics(Kind::Blind, Scope::All, String::new()),
        Asked::Analytics(Kind::Control, Scope::All, String::new()),
        Asked::Analytics(Kind::Family, Scope::Latest, String::new()),
        Asked::Analytics(Kind::Aim, Scope::All, "head".into()),
        Asked::Analytics(Kind::Accuracy, Scope::All, String::new()),
        Asked::Analytics(Kind::Ttk, Scope::All, String::new()),
        Asked::Compare(vec![]),
        Asked::Compare(vec![1, 2]),
        Asked::Barkskin,
    ];
    for ask in asked {
        let said = answer(&ledger, &who(), &ask);
        assert!(said.is_ok(), "{ask:?}: {said:?}");
        assert!(!said.expect("lines").is_empty(), "{ask:?} said nothing");
    }
    // The hunt report names the killed creature's kind.
    let said = answer(
        &ledger,
        &who(),
        &Asked::Session {
            id: Some(1),
            full: false,
        },
    )
    .expect("report");
    assert!(
        said.iter().any(|l| l.contains(&noun.to_uppercase())),
        "{said:#?}"
    );
}
