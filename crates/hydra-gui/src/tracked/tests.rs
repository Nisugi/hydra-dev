//! Tracked effects: which effect is which, what is missing, and the file.

use super::*;

fn with_effects(category: &str, names: &[&str]) -> GameState {
    let mut state = GameState::default();
    state.effects.clear_category(category);
    for (at, name) in names.iter().enumerate() {
        state.effects.insert(
            at.to_string(),
            hydra_model::Effect {
                category: category.to_owned(),
                text: (*name).to_owned(),
                ends_at: None,
                percent: 100,
            },
        );
    }
    state
}

/// A name's base drops what the game adds after it, so the same effect
/// matches however its strength or element is said.
#[test]
fn an_effect_is_known_by_the_base_of_its_name() {
    assert_eq!(base("Resist Nature (50%)"), "Resist Nature");
    assert_eq!(base("Mage Armor - Fire"), "Mage Armor");
    assert_eq!(base("  Spirit Warding I "), "Spirit Warding I");
    assert!(same("Resist Nature (50%)", "resist nature"));
    assert!(!same("Spirit Warding I", "Spirit Warding II"));
}

/// Tracked once however often it is tracked; a change made to it, and taken
/// out; tracking every effect listed tracks each once.
#[test]
fn tracking_adds_once_changes_and_takes_out() {
    let mut tracked = TrackedEffects::default();
    assert!(tracked.apply(Change::Track(
        Category::ActiveSpells,
        "Spirit Warding I".into()
    )));
    assert!(!tracked.apply(Change::Track(
        Category::ActiveSpells,
        "spirit warding i".into()
    )));
    assert!(tracked.apply(Change::TrackAll(
        Category::Buffs,
        vec!["Rapid Fire".into(), "Resist Nature (50%)".into()],
    )));
    assert_eq!(tracked.effects.len(), 3);
    assert_eq!(tracked.effects[2].name, "Resist Nature", "kept by its base");
    tracked.apply(Change::Color(
        Category::Buffs,
        "Rapid Fire".into(),
        Some([1, 2, 3]),
    ));
    tracked.apply(Change::Missing(Category::Buffs, "Rapid Fire".into(), false));
    tracked.apply(Change::Command(
        Category::Buffs,
        "Rapid Fire".into(),
        Some(" ".into()),
    ));
    let rapid = tracked
        .find(Category::Buffs, "Rapid Fire")
        .expect("tracked");
    assert_eq!(
        (rapid.color, rapid.missing, &rapid.command),
        (Some([1, 2, 3]), false, &None)
    );
    assert!(
        tracked.find(Category::ActiveSpells, "Rapid Fire").is_none(),
        "another list"
    );
    tracked.apply(Change::Untrack(Category::Buffs, "rapid fire".into()));
    assert!(tracked.find(Category::Buffs, "Rapid Fire").is_none());
}

/// Missing: tracked, missing on, and not up; nothing at all before the game
/// has listed the category, which would call every one missing.
#[test]
fn missing_is_tracked_and_not_up() {
    let mut tracked = TrackedEffects::default();
    for name in ["Spirit Warding I", "Spirit Defense", "Heroism"] {
        tracked.apply(Change::Track(Category::ActiveSpells, name.into()));
    }
    tracked.apply(Change::Missing(
        Category::ActiveSpells,
        "Heroism".into(),
        false,
    ));
    let state = with_effects("Active Spells", &["Spirit Warding I"]);
    let missing: Vec<&str> = tracked
        .missing(Category::ActiveSpells, &state)
        .iter()
        .map(|tracked| tracked.name.as_str())
        .collect();
    assert_eq!(missing, ["Spirit Defense"]);
    assert!(
        tracked
            .missing(Category::ActiveSpells, &GameState::default())
            .is_empty(),
        "not listed yet"
    );
}

/// A tracked effect's own command is what its name sends; without one, a
/// spell the character does not know sends nothing.
#[test]
fn the_command_is_its_own_or_none() {
    let state = GameState::default();
    let mut tracked = TrackedEffects::default();
    tracked.apply(Change::Track(
        Category::ActiveSpells,
        "Spirit Warding I".into(),
    ));
    let entry = tracked.effects[0].clone();
    assert_eq!(command(&entry, &state), None, "not known to cast");
    tracked.apply(Change::Command(
        Category::ActiveSpells,
        "Spirit Warding I".into(),
        Some(";cast 101".into()),
    ));
    assert_eq!(
        command(&tracked.effects[0], &state).as_deref(),
        Some(";cast 101")
    );
}

/// Kept in their own file beside the layout, and read back; none when there
/// is no file.
#[test]
fn they_are_kept_beside_the_layout() {
    let dir = std::env::temp_dir().join(format!("hydra-tracked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        TrackedEffects::load(&dir, Some("GS3"), "Ashryn"),
        TrackedEffects::default()
    );
    let mut tracked = TrackedEffects::default();
    tracked.apply(Change::Track(
        Category::Cooldowns,
        "Surge of Strength".into(),
    ));
    tracked.save(&dir, Some("GS3"), "Ashryn").expect("saved");
    assert!(dir.join("gs3_ashryn.tracked.json").exists());
    assert_eq!(TrackedEffects::load(&dir, Some("GS3"), "Ashryn"), tracked);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file that could not be read -- a hand edit that broke it, a later
/// build's -- is kept beside it as `.unread` when the list is next saved,
/// not written over.
#[test]
fn a_file_that_could_not_be_read_is_kept_not_written_over() {
    let dir = std::env::temp_dir().join(format!("hydra-tracked-unread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("made");
    let path = dir.join("gs3_ashryn.tracked.json");
    std::fs::write(&path, "{ broken").expect("written");
    let mut tracked = TrackedEffects::load(&dir, Some("GS3"), "Ashryn");
    assert_eq!(tracked, TrackedEffects::default(), "read as none");
    tracked.apply(Change::Track(
        Category::Cooldowns,
        "Surge of Strength".into(),
    ));
    tracked.save(&dir, Some("GS3"), "Ashryn").expect("saved");
    let kept = dir.join("gs3_ashryn.tracked.json.unread");
    assert_eq!(
        std::fs::read_to_string(&kept).ok().as_deref(),
        Some("{ broken")
    );
    assert_eq!(TrackedEffects::load(&dir, Some("GS3"), "Ashryn"), tracked);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The settings table writes each tracked effect a row, and what it writes
/// reads back the same; a row naming no list, or a colour that is not one,
/// is refused, and an empty row is left out.
#[test]
fn the_table_reads_back_what_it_writes() {
    let mut tracked = TrackedEffects::default();
    tracked.apply(Change::Track(Category::Buffs, "Rapid Fire".into()));
    tracked.apply(Change::Color(
        Category::Buffs,
        "Rapid Fire".into(),
        Some([0x12, 0xab, 0xff]),
    ));
    tracked.apply(Change::Command(
        Category::Buffs,
        "Rapid Fire".into(),
        Some("incant 515".into()),
    ));
    tracked.apply(Change::Missing(Category::Buffs, "Rapid Fire".into(), false));
    let hydra_ui::settings::Value::Table(rows) = table(&tracked).value else {
        panic!("a table");
    };
    assert_eq!(
        rows,
        [["Buffs", "Rapid Fire", "", "#12abff", "incant 515", "no"]
            .map(str::to_owned)
            .to_vec()]
    );
    let written = serde_json::to_string(&rows).expect("written");
    assert_eq!(from_table(&written).expect("read"), tracked.effects);
    assert!(
        from_table(r#"[["Spells","x","","","",""]]"#).is_err(),
        "no such list"
    );
    assert!(
        from_table(r#"[["Buffs","x","","blue","",""]]"#).is_err(),
        "no colour"
    );
    assert_eq!(
        from_table(r#"[["Buffs","","","","",""]]"#).expect("read"),
        [],
        "empty"
    );
}

/// An effect still listed whose time has run out is missing: the list
/// refills when the game sends it again, and until then the clock says.
#[test]
fn an_effect_listed_but_run_out_is_missing() {
    let mut tracked = TrackedEffects::default();
    tracked.apply(Change::Track(Category::Buffs, "Celerity".into()));
    let mut state = GameState::default();
    state.effects.clear_category("Buffs");
    state.effects.insert(
        "506".to_owned(),
        hydra_model::Effect {
            category: "Buffs".to_owned(),
            text: "Celerity".to_owned(),
            ends_at: Some(100),
            percent: 100,
        },
    );
    let mut parser = hydra_protocol::Parser::new();
    for frame in parser.parse_line("<prompt time=\"200\">&gt;</prompt>") {
        state.apply(&frame);
    }
    assert_eq!(state.effects.active("506", 200), Some(false), "guard");
    let missing: Vec<&str> = tracked
        .missing(Category::Buffs, &state)
        .iter()
        .map(|tracked| tracked.name.as_str())
        .collect();
    assert_eq!(missing, ["Celerity"]);
}
