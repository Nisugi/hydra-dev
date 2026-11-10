//! The print read as a tree, and a field found in it by its path and said
//! plainly.

use hydra_model::GameState;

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

/// A print as `{:#?}` writes one, cut down to its shapes.
const PRINTED: &str = "GameState {
    room: Room {
        id: Some(
            \"8213304\",
        ),
        exits: [],
        players: [
            RoomItem {
                noun: \"Aldric\",
                id: \"-1\",
            },
        ],
    },
    roundtime_ends: None,
}";

fn path(steps: &[&str]) -> Vec<String> {
    steps.iter().map(|step| (*step).to_owned()).collect()
}

fn leaf(text: &str) -> Line {
    Line::Leaf(text.to_owned())
}

/// The print read as a tree: a struct or a list opens a branch, a value is a
/// line of its own, and a branch holding one value is that value on one
/// line. A print cut short still reads.
#[test]
fn the_print_reads_as_a_tree() {
    let players = Line::Branch(
        "players:".to_owned(),
        vec![Line::Branch(
            "RoomItem".to_owned(),
            vec![leaf("noun: \"Aldric\","), leaf("id: \"-1\",")],
        )],
    );
    assert_eq!(
        tree(PRINTED),
        [Line::Branch(
            "GameState".to_owned(),
            vec![
                Line::Branch(
                    "room: Room".to_owned(),
                    vec![leaf("id: Some(\"8213304\"),"), leaf("exits: [],"), players],
                ),
                leaf("roundtime_ends: None,"),
            ],
        )]
    );
    assert_eq!(
        tree("GameState {\n    hands: Hands {\n        left: 1,\n        right: 2,"),
        [Line::Branch(
            "GameState".to_owned(),
            vec![Line::Branch(
                "hands: Hands".to_owned(),
                vec![leaf("left: 1,"), leaf("right: 2,")]
            )]
        )]
    );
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

/// Every line the picker finds in a real state's print is found again by
/// its path: a path chosen is one a card can show.
#[test]
fn every_line_the_picker_finds_is_found_by_its_path() {
    let print = format!("{:#?}", GameState::default());
    let printed = tree(&print);
    let lines = top(&printed);
    let found = found(lines, "", 200);
    assert!(found.len() > 20, "a real state has many fields");
    for (path, _) in found {
        assert!(value(lines, &path).is_some(), "{path:?}");
    }
}

/// A print is kept for its character and shared until it is [`EVERY`] old,
/// then taken again; each character has its own.
#[test]
fn a_print_is_kept_until_it_is_old() {
    let state = GameState::default();
    let mut prints = Prints::default();
    let now = std::time::Instant::now();
    let first = prints.print("GS3:Ashryn", &state, now);
    let again = prints.print("GS3:Ashryn", &state, now + EVERY / 2);
    assert!(Arc::ptr_eq(&first, &again), "shared while fresh");
    let later = prints.print("GS3:Ashryn", &state, now + EVERY);
    assert!(!Arc::ptr_eq(&first, &later), "taken again once old");
    assert_eq!(later.text, format!("{state:#?}"));
    prints.print("GS3:Maravel", &state, now);
    assert_eq!(prints.len(), 2, "one print a character");
    prints.retain(|key| *key == "GS3:Maravel");
    assert_eq!(prints.len(), 1);
}

/// A map keyed by pairs keeps every field after it where it is: the line
/// that closes a key and opens its value does both.
#[test]
fn a_map_keyed_by_pairs_keeps_what_follows() {
    #![allow(dead_code, reason = "the structs are only printed")]
    #[derive(Debug)]
    struct Spell {
        name: String,
    }
    #[derive(Debug)]
    struct State {
        laid: std::collections::BTreeMap<(String, String), Spell>,
        profession: Option<String>,
    }
    let laid = std::collections::BTreeMap::from([(
        ("a".to_owned(), "b".to_owned()),
        Spell {
            name: "Sanctuary".to_owned(),
        },
    )]);
    let state = State {
        laid,
        profession: Some("Ranger".to_owned()),
    };
    let lines = tree(&format!("{state:#?}"));
    let path = ["profession".to_owned()];
    assert_eq!(value(top(&lines), &path).as_deref(), Some("Ranger"));
}
