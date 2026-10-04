//! The room: real captures through the parser into the model, then the rules
//! the room keeps.
//!
//! The goldens fold `hydra-protocol`'s scrubbed fixtures (provenance in
//! `hydra-protocol/tests/FIXTURES.md`): `room_populated.xml`, an arena with
//! eleven players and its `<roommeta>`, and `m2_model.xml`, a tavern with a
//! creature in it. They assert facts, not a snapshot.

use hydra_model::{GameState, RoomItem};
use hydra_protocol::Parser;

/// Fold wire text line by line, as the client does.
fn fold(wire: &str) -> GameState {
    let mut parser = Parser::new();
    let mut state = GameState::default();
    for line in wire.lines() {
        for frame in parser.parse_line(line) {
            state.apply(&frame);
        }
    }
    state
}

/// Fold a fixture. An unreadable one folds nothing, which every assertion
/// below fails on.
#[expect(
    clippy::expect_used,
    reason = "a file that cannot be read must fail the test, not parse as nothing"
)]
fn fixture(name: &str) -> GameState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures")
        .join(name);
    fold(&std::fs::read_to_string(path).expect("the file is read"))
}

fn nouns(items: &[RoomItem]) -> Vec<&str> {
    items.iter().map(|item| item.noun.as_str()).collect()
}

fn text(runs: &hydra_protocol::runs::Runs) -> String {
    runs.runs.iter().map(|run| run.text.as_str()).collect()
}

mod golden {
    use super::*;

    #[test]
    fn the_arena_is_where_the_character_is() {
        let room = fixture("room_populated.xml").room;
        assert_eq!(room.id.as_deref(), Some("8213304"), "the <nav> id");
        assert_eq!(
            room.title.as_deref(),
            Some("Duskruin Arena, Dueling Sands - 8213304"),
            "the room window's subtitle, less its leading ' - '"
        );
        assert!(
            room.description
                .as_ref()
                .is_some_and(|d| text(d).starts_with("Spikes protrude outward")),
            "the room desc component"
        );
    }

    #[test]
    fn the_arena_has_no_cardinal_exits_and_says_so() {
        let room = fixture("room_populated.xml").room;
        assert_eq!(
            room.exits,
            Some(vec![]),
            "an empty <compass> is told, not unknown"
        );
    }

    #[test]
    fn the_arena_roster_is_every_player_named() {
        let room = fixture("room_populated.xml").room;
        assert_eq!(
            nouns(&room.players),
            [
                "Aldric", "Bresnik", "Cerdwyn", "Dorlan", "Eshvarr", "Faldrin", "Gwenlyn",
                "Halvorn", "Ithriel", "Jorvath", "Kelmond"
            ]
        );
        assert_eq!(room.players[0].id, "-10202515", "a negative id, verbatim");
        assert!(room.players.iter().all(|p| p.status.is_none()));
        assert!(room.creatures.is_empty() && room.objects.is_empty());
    }

    #[test]
    fn the_arena_environment_is_kept() {
        let meta = fixture("room_populated.xml").room.meta;
        let meta = meta.unwrap_or_default();
        assert_eq!(
            (
                meta.inside,
                meta.sanctuary,
                meta.realm,
                meta.climate,
                meta.terrain
            ),
            (Some(1), Some(1), Some(108), Some(10), Some(14))
        );
    }

    #[test]
    fn the_tavern_creature_is_the_bold_entry() {
        let room = fixture("m2_model.xml").room;
        assert_eq!(room.id.as_deref(), Some("7503251"));
        assert_eq!(room.title.as_deref(), Some("Rawknuckle's, Watering Hole"));
        assert_eq!(nouns(&room.creatures), ["artificer"]);
        assert_eq!(room.creatures[0].id, "240632");
        assert_eq!(room.creatures[0].text, "gaunt masked artificer");
        assert!(
            room.objects.is_empty(),
            "the counter is in the description, not room objs"
        );
        assert!(
            room.saw_players() && room.players.is_empty(),
            "told: nobody here"
        );
    }
}

const OBJS: &str = "<component id='room objs'>  You also see<b> <pushBold/>a \
<a exist=\"412621\" noun=\"lookout\">wary-eyed halfling lookout</a><popBold/></b>, a \
<a exist=\"18122889\" noun=\"arrow\">wooden arrow</a> and a \
<a exist=\"-495692\" noun=\"shop\">squat shop</a> with a faded sign.</component>";

#[test]
fn creatures_are_bold_and_objects_are_the_rest() {
    let room = fold(OBJS).room;
    assert_eq!(nouns(&room.creatures), ["lookout"]);
    assert_eq!(nouns(&room.objects), ["arrow", "shop"]);
    assert_eq!(room.objects[1].id, "-495692");
}

#[test]
fn a_players_update_leaves_the_objects_alone() {
    let state = fold(&format!(
        "{OBJS}\n<component id='room players'>Also here: \
<a exist=\"-1\" noun=\"Kiyna\">Kiyna</a>.</component>"
    ));
    assert_eq!(nouns(&state.room.objects), ["arrow", "shop"]);
    assert_eq!(nouns(&state.room.players), ["Kiyna"]);
}

#[test]
fn an_empty_component_is_told_and_one_never_sent_is_not() {
    let room = fold("<component id='room players'></component>").room;
    assert!(room.saw_players());
    assert!(room.component("room players").is_some());
    assert!(room.component("room objs").is_none());
    assert!(!GameState::default().room.saw_players());
}

#[test]
fn a_link_styled_in_parts_is_one_thing() {
    let room = fold(
        "<component id='room objs'>You also see <a exist=\"7\" noun=\"kobold\">a \
<preset id='speech'>kobold</preset></a>.</component>",
    )
    .room;
    assert_eq!(room.objects.len(), 1, "one link, one object");
    assert_eq!(room.objects[0].text, "a kobold");
}

#[test]
fn exits_are_unknown_until_a_compass_arrives() {
    let state = fold("<nav rm='1'/>");
    assert_eq!(state.room.exits, None);
    let state = fold("<nav rm='1'/>\n<compass><dir value=\"n\"/><dir value=\"out\"/></compass>");
    assert_eq!(
        state.room.exits,
        Some(vec!["n".to_owned(), "out".to_owned()])
    );
}

#[test]
fn a_new_room_forgets_the_last_one() {
    let state = fold(&format!(
        "<nav rm='1'/>\n<compass><dir value=\"n\"/></compass>\n{OBJS}\n<nav rm='2'/>"
    ));
    let room = state.room;
    assert_eq!(room.id.as_deref(), Some("2"));
    assert_eq!(room.exits, None);
    assert!(
        room.creatures.is_empty(),
        "the last room's creatures must not be here"
    );
    assert_eq!(room.components().count(), 0);
}

#[test]
fn the_same_room_declared_again_keeps_what_is_known() {
    let state = fold(&format!(
        "<nav rm='1'/>\n<compass><dir value=\"n\"/></compass>\n{OBJS}\n<nav rm='1'/>"
    ));
    assert_eq!(state.room.exits, Some(vec!["n".to_owned()]));
    assert_eq!(nouns(&state.room.creatures), ["lookout"]);
}

#[test]
fn two_id_less_arrivals_are_two_rooms() {
    let state = fold(&format!("<nav/>\n{OBJS}\n<nav/>"));
    assert!(state.room.creatures.is_empty());
}

#[test]
fn only_the_room_window_names_the_room() {
    let state = fold(
        "<streamWindow id='main' title='Story' subtitle=\" - Elsewhere\"/>\n\
<streamWindow id='percWindow' title='Spells' subtitle=\" - [Active]\"/>",
    );
    assert_eq!(state.room.title, None);
}

#[test]
fn a_player_status_is_the_prose_after_the_link() {
    let players = fold(
        "<component id='room players'>Also here: \
<a exist=\"-1\" noun=\"Demandred\">Demandred</a> who is hiding, \
<a exist=\"-2\" noun=\"Kiyna\">Kiyna</a>.</component>",
    )
    .room
    .players;
    assert_eq!(
        players[0]
            .status
            .as_ref()
            .map(hydra_model::PlayerStatus::as_str),
        Some("hiding")
    );
    assert_eq!(players[1].status, None, "not the player before's");
}

#[test]
fn every_status_form_is_read() {
    for (after, status) in [
        (" who is hiding,", "hiding"),
        (" who is lying down,", "lying down"),
        (" who appears dead.", "dead"),
        (" (hiding)", "hiding"),
        (" (hiding) (stunned)", "hiding stunned"),
    ] {
        let players = fold(&format!(
            "<component id='room players'>Also here: \
<a exist=\"-1\" noun=\"Demandred\">Demandred</a>{after}</component>"
        ))
        .room
        .players;
        assert_eq!(
            players[0]
                .status
                .as_ref()
                .map(hydra_model::PlayerStatus::as_str),
            Some(status),
            "{after:?}"
        );
    }
}

#[test]
fn a_separator_is_not_a_status() {
    for after in [", ", ".", " and ", ""] {
        let players = fold(&format!(
            "<component id='room players'>Also here: \
<a exist=\"-1\" noun=\"Demandred\">Demandred</a>{after}</component>"
        ))
        .room
        .players;
        assert_eq!(players[0].status, None, "{after:?}");
    }
}

#[test]
fn only_players_carry_a_status() {
    let room = fold(
        "<component id='room objs'>  You also see<b> <pushBold/>a \
<a exist=\"1\" noun=\"kobold\">kobold</a><popBold/></b> who is hiding, a \
<a exist=\"2\" noun=\"disk\">disk</a>.</component>",
    )
    .room;
    assert!(
        room.creatures
            .iter()
            .chain(&room.objects)
            .all(|i| i.status.is_none())
    );
}
