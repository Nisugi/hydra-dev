//! A field found by its path through the state's print, said plainly, and
//! named.

use hydra_model::GameState;

use super::super::state::{top, tree};
use super::*;

/// A print as the model's `{:#?}` gives one: a record, a list of records, a
/// map, an absent value.
const PRINT: &str = r#"GameState {
    character: Character {
        name: Some(
            "Ashryn",
        ),
        level: Some(
            42,
        ),
        silver_coins: None,
    },
    effects: [
        Effect {
            name: "Spirit Shield",
            left: 600,
        },
        Effect {
            name: "Bravery",
            left: 30,
        },
    ],
    tags: {
        "rm": 7,
        "note: odd": 1,
    },
}"#;

fn path(steps: &[&str]) -> Vec<String> {
    steps.iter().map(|step| (*step).to_owned()).collect()
}

#[test]
fn a_field_is_found_by_its_path_and_said_plainly() {
    let printed = tree(PRINT);
    let lines = top(&printed);
    let at = |steps: &[&str]| value(lines, &path(steps));
    assert_eq!(at(&["character", "name"]).as_deref(), Some("Ashryn"));
    assert_eq!(at(&["character", "level"]).as_deref(), Some("42"));
    assert_eq!(at(&["character", "silver_coins"]).as_deref(), Some("—"));
    assert_eq!(at(&["effects", "[1]", "name"]).as_deref(), Some("Bravery"));
    assert_eq!(at(&["effects"]).as_deref(), Some("2"), "a list: how many");
    assert_eq!(
        at(&["character"]).as_deref(),
        Some("Character (3)"),
        "a record: what and how many"
    );
    assert_eq!(at(&["tags", "\"rm\""]).as_deref(), Some("7"), "a map's key");
    assert_eq!(
        at(&["tags", "\"note: odd\""]).as_deref(),
        Some("1"),
        "a key with a colon in it"
    );
    assert_eq!(at(&["character", "renamed"]), None, "not found");
    assert_eq!(at(&["character", "level", "deeper"]), None);
}

/// The name is for the editor and the hover text; the card shows the value
/// alone.
#[test]
fn a_field_is_named_by_its_last_step() {
    assert_eq!(name(&path(&["character", "level"])), "level");
    assert_eq!(name(&path(&["character", "silver_coins"])), "silver coins");
    assert_eq!(name(&path(&["effects", "[1]"])), "effects 1");
    assert_eq!(name(&path(&["effects", "[1]", "name"])), "name");
    assert_eq!(name(&path(&["tags", "\"rm\""])), "rm");
}

/// Every line the picker finds in a real state's print is found again by
/// its path: a path chosen is one a card can show.
#[test]
fn every_line_the_picker_finds_is_found_by_its_path() {
    let print = format!("{:#?}", GameState::default());
    let printed = tree(&print);
    let lines = top(&printed);
    let mut found = Vec::new();
    finding(lines, "", &mut Vec::new(), &mut found);
    assert!(found.len() > 20, "a real state has many fields");
    for (path, _) in found {
        assert!(value(lines, &path).is_some(), "{path:?}");
    }
}
