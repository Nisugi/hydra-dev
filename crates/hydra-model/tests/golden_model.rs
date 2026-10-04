//! **The golden corpus: real wire, folded all the way into the model.**
//!
//! The parser has its own goldens (`hydra-protocol/tests/golden_fixtures.rs`),
//! and they assert *meaning* rather than a snapshot, so they cannot be
//! regenerated past a regression. This file is the golden that reaches
//! **`GameState`**.
//!
//! # Why a golden that reaches the model
//!
//! Hand-made wire snippets test only the shapes their writer remembered. The
//! stance bar is the example: tests that send it inside the `stance` dialog
//! all pass, but the wire also sends it inside `combat` -- 130 times each over
//! 15 files, identical values -- and a `combat` copy falling through to
//! `vitals` would show `pbarStance: 0` sitting beside health. Only real
//! traffic carries that shape.
//!
//! **A hand-written snippet tests the shape you remembered. A cut of the wire
//! tests the shape that exists.** This file is the second kind.
//!
//! # Provenance
//!
//! `tests/fixtures/m2_model.xml` (9,523 bytes) is cut from a real session log
//! through `hydra_protocol::scrub::Scrubber`
//! (`cargo run -p hydra-protocol --example cut_fixtures -- <raw-dir>`), as the
//! parser fixtures are. Its provenance is in `hydra-protocol/tests/FIXTURES.md`
//! and `fixtures_are_scrubbed.rs` proves the redaction held.
//!
//! The source log was chosen as the smallest one that carries every model
//! family these tests cover.
//!
//! # These assert facts, not a snapshot
//!
//! Following `golden_fixtures.rs`'s rule: a snapshot goes *different* on any change and gets regenerated, so each test here names
//! the fact it protects and fails with that fact in the message.

use hydra_model::GameState;
use hydra_protocol::Parser;

/// Fold the golden fixture exactly as the session actor does.
fn golden() -> GameState {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures/m2_model.xml");
    // No `unwrap`/`expect`/`panic!` in a helper: the workspace denies all three
    // and clippy.toml's test allowance covers `#[test]` functions only. An
    // unreadable fixture yields an empty state, which every assertion below
    // fails on loudly -- see `golden_fixtures.rs` for the same reasoning.
    let bytes = std::fs::read(&path).unwrap_or_default();
    let mut state = GameState::default();
    let mut parser = Parser::new();
    for frame in parser.push_bytes(&bytes) {
        state.apply(&frame);
    }
    state
}

// ---------------------------------------------------------------------------
// The regression this file exists for
// ---------------------------------------------------------------------------

#[test]
fn vitals_holds_the_players_gauges_and_nothing_else() {
    // **THE `pbarStance` CASE.** A stance bar inside the `combat` dialog must
    // not reach `vitals`, and only a real capture shows it there.
    //
    // Asserted as an exact set rather than "does not contain pbarStance":
    // naming the one known escapee would not catch the next one, and the set of
    // things that ARE the player's gauges is small and knowable.
    let state = golden();
    let ids: Vec<&str> = state.vitals.keys().map(String::as_str).collect();

    assert_eq!(
        ids,
        vec!["health", "health2", "mana", "spirit", "stamina"],
        "something that is not one of the player's gauges reached `vitals`. One \
         `<progressBar>` shape carries gauges, stance, encumbrance AND \
         advancement; only the enclosing dialog tells them apart."
    );
}

// ---------------------------------------------------------------------------
// Streams
// ---------------------------------------------------------------------------

#[test]
fn the_paired_spell_stream_is_routed_to_its_own_buffer() {
    // Three `<stream id="Spells">` rows in the cut. Without `</stream>`'s pop,
    // these would accumulate in `main` forever.
    let state = golden();
    let spells: Vec<String> = state
        .stream("Spells")
        .iter()
        .map(hydra_protocol::runs::Runs::plain)
        .collect();

    // Three rows, and the third is the wire's own blank spacer -- a paired
    // stream whose whole body is a single space. It is KEPT: the game chose that
    // layout, and a model that dropped whitespace-only rows would reflow
    // somebody else's formatting. The same reasoning as
    // `an_empty_line_inside_a_stream_is_kept` in `stream_routing.rs`.
    assert_eq!(spells, vec!["Minor Spiritual", "Minor Elemental", " "]);
}

#[test]
fn spell_rows_do_not_leak_into_the_main_window() {
    let state = golden();
    let main: String = state
        .stream("")
        .iter()
        .map(hydra_protocol::runs::Runs::plain)
        .collect();
    assert!(
        !main.contains("Minor Spiritual"),
        "a routed stream's content also landed in main: {main:?}"
    );
}

// ---------------------------------------------------------------------------
// Room contents
// ---------------------------------------------------------------------------

#[test]
fn the_room_id_and_description_come_from_the_wire() {
    let state = golden();
    assert_eq!(state.room.id.as_deref(), Some("7503251"));
    assert!(
        state
            .room
            .description
            .as_ref()
            .is_some_and(|d| d.plain().starts_with("Low eaves, stained black with smoke")),
        "the room description was not folded: {:?}",
        state
            .room
            .description
            .as_ref()
            .map(hydra_protocol::runs::Runs::plain)
    );
}

/// The name is what a room the map has no number for is found by. It rides a `<streamWindow>`, after the `<nav>`.
#[test]
fn the_room_is_named_by_its_own_window_and_by_no_other() {
    let state = golden();
    assert_eq!(
        state.room.title.as_deref(),
        Some("Rawknuckle's, Watering Hole")
    );

    // Another window's subtitle is about that window, and a new room starts
    // unnamed rather than wearing the last room's name.
    let mut state = state;
    state.apply(&hydra_protocol::Frame::StreamWindow {
        id: "percWindow".into(),
        title: Some("Spells".into()),
        subtitle: Some(" - [Active]".into()),
        attrs: hydra_protocol::frame::Attrs::default(),
    });
    assert_eq!(
        state.room.title.as_deref(),
        Some("Rawknuckle's, Watering Hole")
    );
    state.apply(&hydra_protocol::Frame::RoomId {
        id: Some("1".into()),
    });
    assert_eq!(state.room.title, None);
}

#[test]
fn the_creature_is_separated_from_the_room_by_its_boldness() {
    // One bold entry in `room objs`. There is no separate creature feed -- the
    // same component carries creatures and items, and `<pushBold/>` is the only
    // thing that tells them apart.
    let state = golden();
    let creatures: Vec<&str> = state
        .room
        .creatures
        .iter()
        .map(|c| c.noun.as_str())
        .collect();
    assert_eq!(creatures, vec!["artificer"]);
    assert_eq!(
        state.room.creatures[0].text, "gaunt masked artificer",
        "the creature's display text was lost"
    );
}

#[test]
fn an_empty_room_players_component_is_told_rather_than_absent() {
    // `<component id='room players'></component>` -- an EMPTY body is a real
    // update meaning "nobody here", which is distinct from never having been
    // told. 135 of these in the measured sample.
    let state = golden();
    assert!(state.room.players.is_empty());
    assert!(
        state.room.saw_players(),
        "an empty players component was indistinguishable from silence"
    );
}

#[test]
fn every_room_component_is_buffered_independently() {
    // Each component is saved, buffered and updated independently: it is the
    // real-time feed. Five components in one burst, and none may drop another.
    let state = golden();
    let ids: Vec<&str> = state.room.components().map(|(id, _)| id).collect();
    assert_eq!(
        ids,
        vec![
            "room desc",
            "room exits",
            "room objs",
            "room players",
            "sprite"
        ]
    );
}

#[test]
fn the_empty_sprite_component_is_kept() {
    // The game sends `sprite` EMPTY on every room change, so an
    // unchanged-check would need an exception for it. The model has no
    // unchanged-check, so this holds without one -- and this is what catches
    // one being added.
    let state = golden();
    assert!(
        state.room.component("sprite").is_some(),
        "the empty sprite component was skipped"
    );
}

// ---------------------------------------------------------------------------
// The character dialogs
// ---------------------------------------------------------------------------

#[test]
fn the_expr_dialog_is_folded_from_real_traffic() {
    let state = golden();
    assert_eq!(
        state.character.experience.level.as_deref(),
        Some("Level 100")
    );
    assert_eq!(
        state.character.experience.mind_state.as_deref(),
        Some("clear as a bell")
    );
}

#[test]
fn the_stance_is_read_and_is_not_a_vital() {
    let state = golden();
    assert_eq!(
        state.character.stance.as_deref(),
        Some("defensive (100%)"),
        "the stance bar did not reach the character"
    );
    assert_eq!(state.character.stance_percent, Some(100));
}

#[test]
fn encumbrance_carries_both_the_level_and_the_prose() {
    let state = golden();
    assert_eq!(state.character.encumbrance.level.as_deref(), Some("None"));
    assert_eq!(
        state.character.encumbrance.detail.as_deref(),
        Some("You are not encumbered enough to notice."),
        "the `encumblurb` label was dropped"
    );
}

#[test]
fn scars_are_read_from_the_injuries_dialog_and_healthy_parts_are_not() {
    // Five scarred parts in this capture, and the rest of the body sent as
    // `name == id`. A model storing healthy parts as zeroes would report all
    // sixteen.
    let state = golden();
    let scarred: Vec<&str> = state
        .character
        .injuries
        .keys()
        .map(String::as_str)
        .collect();

    assert_eq!(
        scarred,
        vec!["back", "leftEye", "neck", "rightHand", "rightLeg"],
        "the injury map is not exactly the hurt parts"
    );
    assert!(
        state
            .character
            .injuries
            .values()
            .all(|i| i.scar == 1 && i.wound == 0),
        "a scar left a wound in place, double-counting one injury: {:?}",
        state.character.injuries
    );
}

#[test]
fn a_map_tile_in_this_capture_is_not_taken_for_an_injury() {
    // The cut includes `<dialogData id='mapViewMain'><image id='nomap' .../>`.
    // `Frame::InjuryImage` carries its dialog so that is not reported as a
    // body part -- and 1,313 of 2,155 `<image>` tags in the corpus are these.
    let state = golden();
    assert!(
        !state.character.injuries.contains_key("nomap"),
        "a map tile was folded in as a body part"
    );
}

// ---------------------------------------------------------------------------
// Inventory
// ---------------------------------------------------------------------------

#[test]
fn the_container_listing_is_folded_with_its_title() {
    let state = golden();
    let stow = state
        .inventory
        .container("stow")
        .expect("the backpack is declared in the cut");

    assert_eq!(stow.title.as_deref(), Some("My Backpack"));
    assert_eq!(
        stow.items.len(),
        20,
        "the container's item count changed: {:?}",
        stow.items.iter().map(|i| &i.noun).collect::<Vec<_>>()
    );
}

#[test]
fn the_container_does_not_list_itself() {
    // `<inv id='stow'>In the <a exist="94358989" noun="backpack">backpack</a>:`
    // -- the header names the container. This capture is the `stow` case, where
    // the window id and the object's `exist` id DIFFER, so the exclusion has to
    // go through `<container target='#94358989'>`.
    let state = golden();
    let nouns: Vec<&str> = state
        .inventory
        .container("stow")
        .map(|c| c.items.iter().map(|i| i.noun.as_str()).collect())
        .unwrap_or_default();

    assert!(
        !nouns.contains(&"backpack"),
        "the container listed itself as its own contents: {nouns:?}"
    );
}

// ---------------------------------------------------------------------------
// Noun resolution
// ---------------------------------------------------------------------------

#[test]
fn a_noun_from_this_capture_resolves_to_the_thing_it_names() {
    let state = golden();
    let found = state.resolve_noun("artificer");

    assert_eq!(found.len(), 1, "expected exactly the one creature");
    assert_eq!(found[0].found_in, hydra_model::Where::Creature);
    assert_eq!(found[0].item.text, "gaunt masked artificer");
}

#[test]
fn a_carried_item_resolves_to_its_container() {
    // Resolution spans the room and the inventory, and reports WHICH, because
    // where a thing is changes what a command can do with it.
    let state = golden();
    let carried: Vec<_> = state
        .inventory
        .container("stow")
        .map(|c| c.items.clone())
        .unwrap_or_default();
    let first = carried.first().expect("the backpack holds items");

    let found = state.find_by_id(&first.id).expect("it must be findable");
    assert_eq!(found.found_in, hydra_model::Where::Container("stow"));
}

// ---------------------------------------------------------------------------
// The whole fold, across a reconnect
// ---------------------------------------------------------------------------

#[test]
fn a_reconnect_forgets_only_what_the_connection_owned() {
    // Unknown versus known, on real traffic rather than on a snippet.
    //
    // A reconnect does not send the room and the character model to Unknown.
    // Time stops for nearly everything while a character is offline, and it
    // cannot change rooms while logged off.
    //
    // A logged-off character is out of the world, so what it knew is still
    // true. What a reconnect forgets is what belonged to the CONNECTION -- the
    // clock's extrapolation, the idle warning, half-assembled lines -- plus
    // container contents, which the burst does not re-send.
    let mut state = golden();
    assert!(state.room.id.is_some());
    assert!(!state.inventory.is_empty());
    assert!(!state.character.injuries.is_empty());

    state.invalidate_for_reconnect();

    assert!(
        state.room.id.is_some(),
        "the room survives: a logged-off character does not walk anywhere"
    );
    assert!(
        state.inventory.is_empty(),
        "container CONTENTS are the one inventory fact the burst does not          re-send, so a stale mirror would never be corrected"
    );
    assert!(
        !state.character.injuries.is_empty(),
        "wounds do not heal while the character is out of the world, and the          burst carries `dialogData id='injuries'` regardless"
    );
    assert!(state.streams().next().is_none());
    assert!(
        !state.vitals.is_empty(),
        "vitals are RETAINED -- the burst re-sends them, so clearing opens a \
         window where health reads Unknown for no reason"
    );
}
