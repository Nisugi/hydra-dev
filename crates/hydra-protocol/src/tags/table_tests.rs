//! Tests for the wire-tag table. `arms.rs` beside it reads the dispatch arms
//! for the handler-arm coverage test.

use super::*;

#[test]
fn the_table_is_sorted_and_has_no_duplicates() {
    // Goes RED on a misplaced insert: appending "aaa" fails on the first
    // pair that straddles it. Strict `<` also catches a duplicate.
    for pair in KNOWN_WIRE_TAGS.windows(2) {
        assert!(
            pair[0] < pair[1],
            "KNOWN_WIRE_TAGS must stay ASCII-sorted and distinct: {:?} \
             does not precede {:?}. is_known() binary-searches this table, \
             so a mis-sort silently makes OTHER tags report unknown and \
             spray into the user's text stream.",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn the_table_holds_130_tags() {
    // 130 since `sagaImage` and `sagaimage`: a picture a Lich script
    // places in the text.
    assert_eq!(
        known_count(),
        130,
        "the table holds 130 tags. If a tag was deliberately added or \
         removed, change this number in the same commit and say why."
    );
    for (tag, why) in [
        ("c", "the player's own typed command"),
        ("map", "the automapper dialog, plain server output"),
        ("mapInfo", "automapper position and zoom"),
        ("streamBox", "a text box inside a dialog"),
        (
            "FEStart",
            "session start, sibling of the FEVersion already listed",
        ),
        (
            "style",
            "the room-name/room-desc preset switch, handled here as markup; \
             the handler-arm cross-check covers it, since the corpus replay \
             cannot see a tag that has its own dispatch arm",
        ),
        (
            "clearDialogData",
            "has a dispatch arm; listed on the handler's authority rather \
             than the corpus's",
        ),
        (
            "closeContainers",
            "recognised by the game's own client, though not yet seen in \
             recorded traffic",
        ),
        (
            "room",
            "recognised by the game's own client, though not yet seen in \
             recorded traffic. Distinct from roomDesc",
        ),
        ("task", "an <objective> child carrying quest progress"),
        (
            "egMerchant",
            "an Ebon Gate merchant, recognised by the game's own client \
             though not yet seen in recorded traffic",
        ),
    ] {
        assert!(is_known(tag), "`{tag}` is {why}");
    }
}

#[test]
fn every_tag_with_a_handler_arm_is_in_the_table() {
    use super::arms::{include_str_of_sibling, match_arm_names};
    // The table and the dispatch match arms are TWO SPELLINGS OF ONE
    // FACT, and only this keeps them in step.
    //
    // The corpus replay only counts `UnknownTag { name } if !is_known(name)`,
    // but `is_known` is consulted at the END of dispatch, after every
    // explicit name arm. A tag with its own arm never reaches the check, so
    // its table entry is dead weight the replay cannot see -- and most of
    // the entries have such an arm.
    //
    // This test reads the arms out of the source. It is lexical: a name
    // built by a macro or assembled from pieces is invisible. That is
    // acceptable here because the failure it guards -- someone edits the
    // table and not the dispatcher, or vice versa -- is a hand edit to a
    // literal, which is exactly what a literal scan sees.
    //
    // **Every file holding a name arm is listed.** A split moves code out
    // from under a lexical scan without changing a line of it. Nothing
    // fails; the scan simply stops seeing it. When a file in this list is
    // split, its children belong here.
    let sources = [
        include_str_of_sibling("parser/dispatch.rs"),
        include_str_of_sibling("parser/thin.rs"),
        include_str_of_sibling("parser/markup.rs"),
        include_str_of_sibling("parser.rs"),
    ];
    let mut missing = Vec::new();
    for source in &sources {
        for name in match_arm_names(source) {
            if !is_known(&name) {
                missing.push(name);
            }
        }
    }
    missing.sort_unstable();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "these tag names have a dispatch arm but are absent from              KNOWN_WIRE_TAGS, so `is_known` disagrees with what the parser              actually handles: {missing:?}"
    );
}

#[test]
fn membership_works_at_both_ends_and_rejects_novelty() {
    // Ends, because a binary search that is off by one fails there first.
    assert!(is_known("FEVersion"));
    assert!(is_known("worldEvent"));
    assert!(is_known("prompt"));
    assert!(is_known("compDef"));
    // Case matters: the wire sends both `closeDialog` and `closedialog`
    // and they are separate entries.
    assert!(is_known("closeDialog"));
    assert!(is_known("closedialog"));
    assert!(!is_known("unknownFutureTag"));
    assert!(!is_known(""));
    // Tags a client injects into its own log, not wire protocol. If one ever
    // arrives it must reach Frame::UnknownTag, not a handler -- but for
    // `vellumTimer`, which a Lich script sends its frontend and Hydra reads
    // as the player's own timer.
    assert!(!is_known("vellumImg"));
    assert!(!is_known("vellumCmd"));
    assert!(is_known("vellumTimer"));
}
