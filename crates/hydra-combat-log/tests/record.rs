//! A hunt replayed from a fixture into a ledger of the test's own: the
//! rows it leaves.
#![expect(
    clippy::expect_used,
    reason = "a test's own setup failing fails the test, as a test does"
)]

use std::sync::Arc;

use hydra_combat_log::{Listing, Recorder};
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

/// Every place a report's blocks show words plainly holds no link marker.
fn no_raw_markers(report: &hydra_report::Report, asked: &str) {
    use hydra_report::{Block, Cell, has_link};
    let plain = |cell: &Cell| match cell {
        Cell::Link(..) | Cell::Linked(_) => false,
        other => has_link(&other.words()),
    };
    for block in &report.blocks {
        let raw = match block {
            Block::Heading(text) | Block::Note(text) => has_link(text),
            Block::Facts(facts) => facts.iter().any(|(n, v)| has_link(n) || plain(v)),
            Block::Table(t) => {
                t.columns.iter().any(|c| has_link(&c.name))
                    || t.rows.iter().chain(t.footer.iter()).flatten().any(plain)
            }
            Block::Chart(c) => {
                has_link(&c.title)
                    || c.categories
                        .iter()
                        .chain(c.notes.iter())
                        .any(|t| has_link(t))
            }
            Block::Text(_) => false,
        };
        assert!(!raw, "{asked}: a link's markers shown plainly in {block:?}");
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
        Asked::Sessions(Scope::Last(10)),
        Asked::Sessions(Scope::Between(1, 2)),
        Asked::Aggregate(Scope::All),
        Asked::Aggregate(Scope::Last(2)),
        Asked::Abilities(Scope::Latest),
        Asked::Abilities(Scope::All),
        Asked::Attacks(Listing {
            scope: Scope::All,
            recent: None,
            page: 1,
            per: 5,
        }),
        Asked::Attacks(Listing {
            scope: Scope::Latest,
            recent: Some(None),
            page: 2,
            per: 5,
        }),
        Asked::Attacks(Listing {
            scope: Scope::Latest,
            recent: Some(Some(3)),
            page: 1,
            per: 20,
        }),
        Asked::AttackById(1),
        Asked::AttackById(9999),
        Asked::AttackByName(None, None),
        Asked::AttackByName(Some("unknown".into()), None),
        Asked::Creatures(Listing {
            scope: Scope::All,
            recent: None,
            page: 1,
            per: 5,
        }),
        Asked::Creatures(Listing {
            scope: Scope::All,
            recent: Some(None),
            page: 1,
            per: 5,
        }),
        Asked::Creatures(Listing {
            scope: Scope::All,
            recent: Some(Some(2)),
            page: 1,
            per: 20,
        }),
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
        Asked::Flare(Some("barkskin".into())),
        Asked::FlareAlongside("nothing".into()),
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
        Asked::Intercepts(Scope::All),
        Asked::Intercepts(Scope::Latest),
        Asked::Gear(Scope::All),
        Asked::Gear(Scope::Latest),
        Asked::Biggest(Scope::All, 5),
        Asked::Chunk(1, 1),
        Asked::Ucs(Scope::All, None),
        Asked::Ucs(Scope::All, Some("jab".into())),
        Asked::Ucs(Scope::All, Some("combined".into())),
    ];
    for ask in asked {
        let said = answer(&ledger, &who(), &ask);
        assert!(said.is_ok(), "{ask:?}: {said:?}");
        assert!(!said.expect("lines").is_empty(), "{ask:?} said nothing");
        // A link's markers reach the window only where it draws them as
        // links: a link cell, a cell of linked words, a line of text.
        let report = hydra_combat_log::answer_report(&ledger, &who(), &ask).expect("blocks");
        no_raw_markers(&report, &format!("{ask:?}"));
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

/// Every report the catalogue names is one the parser knows, with each kind
/// of argument it says it takes; and a line run is the same as parsed and
/// answered.
#[test]
fn every_catalogued_report_parses_with_what_it_takes() {
    use hydra_combat_log::{CATALOG, Takes};
    for entry in CATALOG {
        let arguments: &[&str] = match entry.takes {
            Takes::Nothing => &[""],
            Takes::Scope => &["", "all", "last 3", "7", "between 2 5"],
            Takes::Name => &["", "warg"],
        };
        for argument in arguments {
            let line = entry.command(argument);
            let rest = line.trim_start_matches("cstats").trim();
            assert!(
                hydra_combat_log::parse(rest).is_ok(),
                "{}: `{line}` does not parse",
                entry.name
            );
        }
        assert!(entry.matches(entry.name));
        assert!(
            entry.matches(
                &entry
                    .blurb
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_uppercase()
            )
        );
    }
    assert!(
        hydra_combat_log::CATALOG
            .iter()
            .any(|e| e.matches("barrier stopped"))
    );
    assert!(!hydra_combat_log::CATALOG.iter().any(|e| e.matches("zebra")));
}

/// The listing words are read and said back; the page a title says is
/// read off it.
#[test]
fn listing_words_are_read_and_said_back() {
    use hydra_combat_log::Asked;
    use hydra_combat_log::report::Scope;
    let Ok(Asked::Attacks(listing)) = hydra_combat_log::parse("attacks all recent page 3 per 50")
    else {
        panic!("a listing");
    };
    assert_eq!(
        listing,
        Listing {
            scope: Scope::All,
            recent: Some(None),
            page: 3,
            per: 50
        }
    );
    assert_eq!(listing.words(), "recent page 3 per 50");
    assert!(matches!(
        hydra_combat_log::parse("creatures between 2 5 recent 7"),
        Ok(Asked::Creatures(Listing {
            scope: Scope::Between(2, 5),
            recent: Some(Some(7)),
            page: 1,
            per: 20
        }))
    ));
    assert!(matches!(
        hydra_combat_log::parse("attack fire 2"),
        Ok(Asked::AttackByName(Some(_), Some(2)))
    ));
    assert_eq!(
        hydra_combat_log::paged(&[
            "Attacks by damage - ALL 3 SESSIONS (page 2 of 7, 20 a page, 130 rows)".to_owned()
        ]),
        Some((2, 7))
    );
    assert_eq!(
        hydra_combat_log::paged(&["No attacks recorded.".to_owned()]),
        None
    );
}

/// `wire` through the parser and `state`, each closed chunk's facts into
/// `recorder`.
fn feed(state: &mut GameState, recorder: &mut Recorder, wire: &[u8]) {
    let mut parser = Parser::new();
    for frame in parser.push_bytes(wire) {
        let prompt = matches!(frame, Frame::Prompt { .. });
        state.apply(&frame);
        if prompt {
            for facts in state.combat_mut().take_facts() {
                recorder.record(&facts, 1_000_000).expect("recorded");
            }
        }
    }
}

/// A hunt is recorded with the gemstones equipped as it opened, a row per
/// property; a gemstone unequipped between hunts ends the hunt under way,
/// and the next opens with the new set.
#[test]
fn a_hunt_keeps_the_set_it_ran_with_and_a_change_ends_it() {
    let dir = std::env::temp_dir().join(format!("hydra-combat-log-gems-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
    let tables = Arc::new(CritTables::load().expect("crit tables"));
    let mut state = GameState::default();
    state.combat_mut().set_crit_tables(tables);
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../hydra-model/tests/fixtures/"
    );
    let kill = std::fs::read(format!("{path}smithy_kill.xml")).expect("the fixture");
    let listing = include_bytes!("../../hydra-protocol/tests/fixtures/gem_list_all.xml");
    feed(&mut state, &mut recorder, listing);
    assert_eq!(recorder.hunt(), None, "a listing alone opens no hunt");
    feed(&mut state, &mut recorder, &kill);
    let first = recorder.hunt().expect("a hunt open");
    assert_eq!(
        count(
            &ledger,
            &format!("SELECT COUNT(*) FROM hunt_gemstones WHERE hunt_id = {first}")
        ),
        8,
        "four gemstones equipped, eight properties between them"
    );
    assert_eq!(
        count(
            &ledger,
            &format!(
                "SELECT rank FROM hunt_gemstones WHERE hunt_id = {first} AND mnemonic = 'mirrorimage'"
            )
        ),
        1
    );
    feed(
        &mut state,
        &mut recorder,
        // The fixture ends mid-line, inside a stream: a pop and a prompt
        // close it first.
        b"<popStream/>\n<prompt time=\"1791346081\">&gt;</prompt>\n\
          Focusing briefly, you release your attunement on your sanguine jewel and cease to \
          benefit from its powers.\n<prompt time=\"1791346082\">&gt;</prompt>\n",
    );
    assert_eq!(recorder.hunt(), None, "a set changed: the hunt is over");
    feed(&mut state, &mut recorder, &kill);
    let second = recorder.hunt().expect("a hunt open");
    assert_ne!(second, first);
    assert_eq!(
        count(
            &ledger,
            &format!("SELECT COUNT(*) FROM hunt_gemstones WHERE hunt_id = {second}")
        ),
        5
    );
    assert_eq!(
        count(
            &ledger,
            &format!(
                "SELECT COUNT(*) FROM hunt_gemstones WHERE hunt_id = {second} AND mnemonic = 'mirrorimage'"
            )
        ),
        0
    );
    // The hunt's report says what it ran with.
    let conn = ledger.reader().expect("a reader");
    let said = hydra_combat_log::report::session(conn.connection(), &who(), Some(first), false)
        .expect("the report");
    let gems = said
        .iter()
        .find(|l| l.starts_with("  Gemstones: "))
        .expect("a gemstones line");
    assert!(
        gems.contains(
            "a broken sanguine jewel (Bold Brawler 1/5, Hunter's Afterimage 3/5, Mirror Image 1/5)"
        ),
        "{gems}"
    );
    let said = hydra_combat_log::report::session(conn.connection(), &who(), Some(second), false)
        .expect("the report");
    let gems = said
        .iter()
        .find(|l| l.starts_with("  Gemstones: "))
        .expect("a gemstones line");
    assert!(!gems.contains("Mirror Image"), "{gems}");
}

/// A swing's hands, a volley arrow's round, the gauntlets' flare and the
/// worn list reach the rows, and the reports read them: the hunt's worn
/// line, the flare report's weapon and round tables, the gear report.
#[test]
#[allow(clippy::too_many_lines)]
fn a_swing_is_recorded_with_what_made_it() {
    let dir = std::env::temp_dir().join(format!("hydra-combat-log-gear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
    let tables = Arc::new(CritTables::load().expect("crit tables"));
    let mut state = GameState::default();
    state.combat_mut().set_crit_tables(tables);
    let skald = "<pushBold/><a exist=\"860068900\" noun=\"skald\">a grim gigas skald</a><popBold/>";
    let wire = format!(
        "<clearStream id='inv' ifClosed=''/><pushStream id='inv'/>Your worn items are:\n  a <a exist=\"859975832\" noun=\"gauntlets\">pair of dusky centaur hide gauntlets</a>\n<popStream/>\n\
         <left exist=\"859975828\" noun=\"bow\">glowbark long bow</left>\n\
         You nock a faewood arrow fletched with plain white feathers in your glowbark long bow.\n\
         You feel drained.\n\
         You fire a faewood arrow at {skald}!\n\
           AS: +594 vs DS: +327 with AvD: +38 + d100 roll: +96 = +401\n\
            ... and hit for 88 points of damage!\n\
          ** Your glowbark long bow glows brightly for a moment, consuming the magical energies around {skald}! **\n\
         <prompt time=\"1791346081\">&gt;</prompt>\n\
         <left exist=\"859975948\" noun=\"longbow\">ruic longbow</left>\n\
         Raising your ruic longbow high, you loose arrow after arrow as fast as you can, filling the sky with a volley of deadly projectiles!\n\
         An ominous shadow falls over your surroundings as a whistling hail of arrows arcs down from above!\n\
         An arrow pierces {skald}!\n\
         Vines of vicious briars whip out from your ruic longbow, raking the skald with its thorns.  The skald looks slightly weakened.\n\
         <prompt time=\"1791346082\">&gt;</prompt>\n\
         An ominous shadow falls over your surroundings as a whistling hail of arrows arcs down from above!\n\
         An arrow skewers {skald}!\n\
         <prompt time=\"1791346083\">&gt;</prompt>\n"
    );
    feed(&mut state, &mut recorder, wire.as_bytes());
    let hunt = recorder.hunt().expect("a hunt open");
    let q = |sql: &str| count(&ledger, &sql.replace("{hunt}", &hunt.to_string()));
    assert_eq!(
        q("SELECT left_item FROM attacks WHERE hunt_id = {hunt} AND name = 'fire'"),
        859_975_828
    );
    assert_eq!(
        q(
            "SELECT COUNT(*) FROM attacks WHERE hunt_id = {hunt} AND name = 'volley' AND left_item = 859975948"
        ),
        2
    );
    assert_eq!(
        q(
            "SELECT round FROM attacks WHERE hunt_id = {hunt} AND name = 'volley' ORDER BY seq LIMIT 1"
        ),
        1
    );
    assert_eq!(
        q("SELECT MAX(round) FROM attacks WHERE hunt_id = {hunt} AND name = 'volley'"),
        2
    );
    assert_eq!(
        q(
            "SELECT COUNT(*) FROM flares f JOIN attacks a ON a.id = f.attack_id WHERE a.hunt_id = {hunt} AND f.name = 'dispel' AND f.source = 'gloves'"
        ),
        1
    );
    assert_eq!(
        q(
            "SELECT COUNT(*) FROM flares f JOIN attacks a ON a.id = f.attack_id WHERE a.hunt_id = {hunt} AND f.name = 'briar' AND f.source IS NULL"
        ),
        1
    );
    assert_eq!(
        q("SELECT COUNT(*) FROM hunt_gear WHERE hunt_id = {hunt} AND slot = 'worn'"),
        1
    );
    let conn = ledger.reader().expect("a reader");
    let said = hydra_combat_log::report::session(conn.connection(), &who(), Some(hunt), false)
        .expect("the report");
    assert!(
        said.iter()
            .any(|l| l == "  Worn: pair of dusky centaur hide gauntlets"),
        "{said:#?}"
    );
    let said = hydra_combat_log::analytics::flare(conn.connection(), &who(), Some("briar"))
        .expect("the report");
    let text = said.text().join("\n");
    assert!(text.contains("ruic longbow"), "{text}");
    assert!(
        text.contains("volley round 1") && text.contains("volley round 2"),
        "{text}"
    );
    let said = hydra_combat_log::analytics::flare(conn.connection(), &who(), Some("dispel"))
        .expect("the report");
    let text = said.text().join("\n");
    assert!(text.contains("gloves 1"), "{text}");
    assert!(text.contains("First flight"), "{text}");
    let said = hydra_combat_log::analytics::gear(
        conn.connection(),
        &who(),
        &hydra_combat_log::report::Scope::Latest,
    )
    .expect("the report");
    let text = said.join("\n");
    assert!(
        text.contains("glowbark long bow") && text.contains("ruic longbow"),
        "{text}"
    );
    assert!(text.contains("briar 1"), "{text}");
    assert!(
        text.contains("The gauntlets' flares (You feel drained.): dispel 1"),
        "{text}"
    );
    assert!(
        text.contains("pair of dusky centaur hide gauntlets"),
        "{text}"
    );
}

/// The thorns' block and lash reach the rows with the wall known to be
/// up, and the reports read them as a block before any roll, not a hit
/// that would have been: the thorns' own rates, and the intercepts'
/// layers.
#[test]
fn a_block_before_the_roll_is_not_a_hit_that_would_have_been() {
    let dir = std::env::temp_dir().join(format!("hydra-combat-log-thorns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
    let tables = Arc::new(CritTables::load().expect("crit tables"));
    let mut state = GameState::default();
    state.combat_mut().set_crit_tables(tables);
    let warg = "<pushBold/><a exist=\"698661495\" noun=\"warg\">a niveous giant warg</a><popBold/>";
    let wire = format!(
        "<dialogData id='Active Spells' clear='t'></dialogData><dialogData id='Active Spells'><progressBar id='640' value='99' text=\"Wall of Thorns\" left='22%' top='0' width='76%' height='15' time='01:00:00'/></dialogData>\n\
         The thorny barrier surrounding you blocks the attack from the {warg}!\n\
         One of the vines surrounding you lashes out at the {warg}, scraping a thorn across its body!  The niveous giant warg flinches slightly.\n\
         <prompt time=\"1791346081\">&gt;</prompt>\n\
         With a quick lunge, {warg} tries to hamstring you with its jaws!\n\
         [SMR result: 28 (Open d100: 114, Penalty: 3)]\n\
         {warg}'s swing goes wide!\n\
         <prompt time=\"1791346082\">&gt;</prompt>\n\
         With a quick lunge, {warg} tries to hamstring you with its jaws!\n\
         [SMR result: 140 (Open d100: 114, Penalty: 3)]\n\
         The warg's jaws close on your left arm!\n\
            ... 20 points of damage!\n\
         <prompt time=\"1791346083\">&gt;</prompt>\n"
    );
    feed(&mut state, &mut recorder, wire.as_bytes());
    let hunt = recorder.hunt().expect("a hunt open");
    let q = |sql: &str| count(&ledger, &sql.replace("{hunt}", &hunt.to_string()));
    assert_eq!(
        q(
            "SELECT COUNT(*) FROM attacks a WHERE a.hunt_id = {hunt} AND a.inbound = 1 AND EXISTS (SELECT 1 FROM hunt_effects e JOIN names n ON n.id = e.name_id WHERE e.hunt_id = a.hunt_id AND n.name = 'Wall of Thorns' AND e.began_at <= a.occurred_at AND (e.ended_at IS NULL OR a.occurred_at < e.ended_at))"
        ),
        3
    );
    assert_eq!(
        q(
            "SELECT COUNT(*) FROM flares f JOIN attacks a ON a.id = f.attack_id WHERE a.hunt_id = {hunt} AND f.name = 'wall_of_thorns'"
        ),
        1
    );
    let conn = ledger.reader().expect("a reader");
    let said =
        hydra_combat_log::analytics::flare(conn.connection(), &who(), Some("wthorns640_block"))
            .expect("the report");
    let text = said.text().join("\n");
    assert!(
        text.contains("Blocks: 1 in 1 hunts, before any roll"),
        "{text}"
    );
    assert!(
        text.contains("1/3 (33.3%) of the attacks at you were blocked"),
        "{text}"
    );
    assert!(text.contains("1/1 (100.0%) of the blocks lashed"), "{text}");
    assert!(
        !text.contains("would have hit:"),
        "a block says nothing of a hit: {text}"
    );
    let said = hydra_combat_log::analytics::intercepts(
        conn.connection(),
        &who(),
        &hydra_combat_log::report::Scope::Latest,
    )
    .expect("the report");
    let text = said.join("\n");
    assert!(
        text.contains("Creature attacks at you: 3    blocked before any roll: 1/3"),
        "{text}"
    );
    assert!(text.contains("Past the barriers: 2"), "{text}");
    assert!(text.contains("blocks before the roll"), "{text}");
}

/// What was up over a hunt is kept as intervals: a spell listed as the
/// hunt opens begins with it, one that drops from the dialog ends at that
/// chunk, the bark read off its lines is one of them, and the hunt's close
/// ends what is still open. Each name is kept once.
#[test]
fn effects_are_kept_as_intervals_over_the_hunt() {
    let dir = std::env::temp_dir().join(format!("hydra-combat-log-effects-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _scratch = Scratch(dir.clone());
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
    let tables = Arc::new(CritTables::load().expect("crit tables"));
    let mut state = GameState::default();
    state.combat_mut().set_crit_tables(tables);
    let warg = "<pushBold/><a exist=\"698661495\" noun=\"warg\">a niveous giant warg</a><popBold/>";
    let bars = |spells: &str| {
        format!(
            "<dialogData id='Active Spells' clear='t'></dialogData><dialogData id='Active Spells'>{spells}</dialogData>\n"
        )
    };
    let thorns = "<progressBar id='640' value='99' text=\"Wall of Thorns\" left='22%' top='0' width='76%' height='15' time='01:00:00'/>";
    let celerity = "<progressBar id='506' value='50' text=\"Celerity\" left='22%' top='16' width='76%' height='15' time='00:01:00'/>";
    let swing = format!(
        "With a quick lunge, {warg} tries to hamstring you with its jaws!\n\
         [SMR result: 28 (Open d100: 114, Penalty: 3)]\n\
         {warg}'s swing goes wide!\n"
    );
    let wire = format!(
        "{}A knobby layer of bark swiftly forms on you.\n{swing}<prompt time=\"1791346081\">&gt;</prompt>\n\
         {}{swing}<prompt time=\"1791346090\">&gt;</prompt>\n",
        bars(&format!("{thorns}{celerity}")),
        bars(thorns)
    );
    feed(&mut state, &mut recorder, wire.as_bytes());
    let hunt = recorder.hunt().expect("a hunt open");
    let q = |sql: &str| count(&ledger, &sql.replace("{hunt}", &hunt.to_string()));
    assert_eq!(
        q("SELECT COUNT(*) FROM hunt_effects WHERE hunt_id = {hunt}"),
        3,
        "the thorns, the celerity and the bark"
    );
    assert_eq!(
        q(
            "SELECT e.ended_at FROM hunt_effects e JOIN names n ON n.id = e.name_id WHERE e.hunt_id = {hunt} AND n.name = 'Celerity'"
        ),
        1_791_346_090,
        "the celerity ended with the chunk that no longer listed it"
    );
    assert_eq!(
        q(
            "SELECT COUNT(*) FROM hunt_effects e JOIN names n ON n.id = e.name_id WHERE e.hunt_id = {hunt} AND n.name = 'Barkskin' AND n.number = 605 AND e.ended_at IS NULL"
        ),
        1
    );
    assert_eq!(
        q("SELECT n.number FROM names n WHERE n.kind = 'spell' AND n.name = 'Wall of Thorns'"),
        640
    );
    recorder.close().expect("closed");
    assert_eq!(
        q("SELECT COUNT(*) FROM hunt_effects WHERE hunt_id = {hunt} AND ended_at IS NULL"),
        0,
        "the close ended what was still open"
    );
    let conn = ledger.reader().expect("a reader");
    let said = hydra_combat_log::analytics::effects(
        conn.connection(),
        &who(),
        &hydra_combat_log::report::Scope::All,
    )
    .expect("the report");
    let text = said.join("\n");
    assert!(text.contains("Wall of Thorns (640)"), "{text}");
    assert!(text.contains("Barkskin (605)"), "{text}");
    let said = hydra_combat_log::report::session(conn.connection(), &who(), Some(hunt), false)
        .expect("the hunt");
    let text = said.join("\n");
    assert!(
        text.contains("Up: Barkskin, Celerity, Wall of Thorns"),
        "{text}"
    );
}

mod room_feed_deaths {
    use super::{Scratch, count, who};
    use hydra_combat_log::Recorder;
    use hydra_ledger::Ledger;
    use hydra_model::state::combat::event::{AttackEvent, ChunkFacts, EventTarget, Fact, Hit};
    use hydra_model::state::combat::target::Actor;

    fn rat() -> Actor {
        Actor {
            id: Some(4242),
            noun: Some("rat".to_owned()),
            name: "a giant rat".to_owned(),
        }
    }

    fn attack(name: &str, damage: &[u32]) -> AttackEvent {
        let mut event = AttackEvent::default();
        name.clone_into(&mut event.name);
        event.target = EventTarget::Creature(rat());
        event.hits = damage
            .iter()
            .enumerate()
            .map(|(line, &damage)| Hit {
                damage,
                crit: None,
                line,
            })
            .collect();
        event
    }

    /// Each chunk recorded in turn, then the room feed's death: the kill's
    /// credit and whether its attack is ours.
    fn credit_after(test: &str, chunks: Vec<Vec<AttackEvent>>) -> (Option<String>, i64) {
        let dir =
            std::env::temp_dir().join(format!("hydra-combat-log-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _scratch = Scratch(dir.clone());
        let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
        let mut recorder = Recorder::open(&ledger, who()).expect("a recorder");
        let mut at = 1_000_000;
        for events in chunks {
            let facts = ChunkFacts {
                events,
                ..ChunkFacts::default()
            };
            recorder.record(&facts, at).expect("recorded");
            at += 1;
        }
        let dead = ChunkFacts {
            facts: vec![Fact::Dead { creature: rat() }],
            ..ChunkFacts::default()
        };
        recorder.record(&dead, at).expect("recorded");
        recorder.close().expect("closed");
        let credit = ledger
            .reader()
            .expect("a reader")
            .connection()
            .query_row(
                "SELECT kill_credit FROM creatures WHERE killed_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .expect("one creature killed");
        let ours = count(
            &ledger,
            "SELECT COUNT(*) FROM creatures c JOIN attacks a ON a.id = c.killed_by_attack_id
             WHERE a.ours = 1",
        );
        (credit, ours)
    }

    #[test]
    fn a_bleed_out_is_credited_to_the_hit_that_opened_the_wound() {
        let mut bleed = attack("bleed", &[4]);
        bleed.unowned = true;
        let (credit, ours) = credit_after(
            "bleed-out",
            vec![vec![attack("hamstring", &[30])], vec![bleed]],
        );
        assert_eq!(credit.as_deref(), Some("last_own_hit"));
        assert_eq!(ours, 1, "the hamstring, not the tick");
    }

    #[test]
    fn a_kill_with_no_damage_on_record_goes_to_the_last_attack() {
        let (credit, ours) = credit_after("no-damage", vec![vec![attack("tremors", &[])]]);
        assert_eq!(credit.as_deref(), Some("last_own_attack"));
        assert_eq!(ours, 1);
    }

    #[test]
    fn a_swing_that_did_no_damage_takes_no_kill_from_one_that_did() {
        let mut blocked = attack("attack", &[0]);
        blocked.foreign_caster = true;
        blocked.attacker = Some(Actor {
            id: Some(-7),
            noun: None,
            name: "Someone".to_owned(),
        });
        let (credit, ours) = credit_after(
            "no-damage-swing",
            vec![vec![attack("attack", &[50])], vec![blocked]],
        );
        assert_eq!(credit.as_deref(), Some("last_own_hit"));
        assert_eq!(ours, 1);
    }

    #[test]
    fn a_death_with_no_attack_on_record_carries_no_credit() {
        let (credit, ours) = credit_after("no-attack", vec![]);
        assert_eq!(credit, None);
        assert_eq!(ours, 0);
    }
}
