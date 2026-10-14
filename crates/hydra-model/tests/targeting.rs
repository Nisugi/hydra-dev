//! What the game says you can attack: the `combat` dialog's `dDBTarget`.
//!
//! `dDBTarget` is part of how a creature is judged hostile or not, before
//! the hostile flag.
//!
//! MEASURED over one live session:
//!
//! ```sh
//! grep -c "<dialogData id='combat'"        -> 2031   # the noisiest dialog
//! grep -c "dDBTarget"                      -> 1034
//! ```
//!
//! The dropdown line here is verbatim from that session.

use hydra_model::GameState;
use hydra_model::state::targeting::{Targeting, parse_ids};
use hydra_protocol::Parser;

/// A real populated dropdown, from the live log.
const WARG: &str = concat!(
    r#"<dialogData id='combat'><dropDownBox id='dDBTarget' value="giant warg" "#,
    r#"cmd="target %dDBTarget%" tooltip='Select Target' content_text="giant warg" "#,
    r##"content_value="#94076783" anchor_left='cmdTarget' anchor_right='cmdAttack' "##,
    r#"height='20' width='80'  top='93' left='0' align='n'/></dialogData>"#,
    "\n",
);

/// The empty state, also verbatim: `none`, and `content_value` is not an id.
const NO_TARGET: &str = concat!(
    r#"<dialogData id='combat'><dropDownBox id='dDBTarget' value="none" "#,
    r#"cmd="target %dDBTarget%" content_text="none" content_value="target help" "#,
    r#"height='20' width='80'/></dialogData>"#,
    "\n",
);

fn fed(wire: &str) -> GameState {
    let mut state = GameState::default();
    for frame in Parser::new().push_bytes(wire.as_bytes()) {
        state.apply(&frame);
    }
    state
}

#[test]
fn a_real_dropdown_reaches_the_model() {
    // The whole point: 1,034 of these a session, and nothing read them.
    let state = fed(WARG);
    assert!(state.targeting.is_stated());
    assert_eq!(state.targeting.current(), Some(94_076_783));
    assert_eq!(state.targeting.name(), Some("giant warg"));
    assert_eq!(state.targeting.ids(), [94_076_783]);
    assert_eq!(state.targeting.is_targetable(94_076_783), Some(true));
    assert_eq!(state.targeting.is_targetable(1), Some(false));
}

#[test]
fn no_target_is_stated_rather_than_unknown() {
    // Stated, not unknown. `value="none"` with `content_value="target help"` -- neither is an
    // id, and the game HAS spoken.
    assert_eq!(GameState::default().targeting.is_targetable(1), None);
    let state = fed(NO_TARGET);
    assert!(state.targeting.is_stated());
    assert!(state.targeting.ids().is_empty());
    assert_eq!(state.targeting.current(), None);
    assert_eq!(
        state.targeting.name(),
        None,
        "`none` is not a creature name"
    );
    assert_eq!(state.targeting.is_targetable(1), Some(false));
}

#[test]
fn content_value_is_a_comma_separated_list() {
    // A comma-separated list, not ONE id. A single id is the common case on
    // the wire, not the shape.
    assert_eq!(parse_ids("#1,#2,#3"), [1, 2, 3]);
    assert_eq!(parse_ids("#94076783"), [94_076_783]);
    // Each entry is `\#(\-?\d+)`: negative ids are players.
    assert_eq!(parse_ids("#-10202515,#42"), [-10_202_515, 42]);
    // Not ids, and not an error -- the wire's empty state.
    assert_eq!(parse_ids("target help"), [] as [i64; 0]);
    assert_eq!(parse_ids(""), [] as [i64; 0]);
    // A malformed entry is skipped rather than taking the rest with it.
    assert_eq!(parse_ids("#1,rubbish,#2"), [1, 2]);
}

#[test]
fn the_current_target_is_the_first_of_the_list() {
    // The selection is the list's leading id.
    let mut t = Targeting::default();
    t.read("#7,#8,#9", Some("a kobold"));
    assert_eq!(t.current(), Some(7));
    assert_eq!(t.ids(), [7, 8, 9]);
}

#[test]
fn a_list_that_does_not_start_with_an_id_has_no_current_target() {
    // The selection is a SECOND match, anchored on the raw attribute
    // (`^\#(\-?\d+)(?:,|$)`), not the first id that survived the split.
    // `none,#123` lists 123 as attackable and selects nothing -- taking the
    // first surviving id would report 123 as the current target.
    let mut t = Targeting::default();
    t.read("none,#123", Some("none"));
    assert_eq!(t.ids(), [123], "still listed as attackable");
    assert_eq!(t.current(), None, "but not the selection");
}

#[test]
fn a_restatement_of_the_same_target_is_not_a_change() {
    // 1,034 rows a session, mostly identical. A consumer must be able to
    // ignore them.
    let mut t = Targeting::default();
    assert!(
        t.read("#94076783", Some("giant warg")),
        "the first is a change"
    );
    assert!(
        !t.read("#94076783", Some("giant warg")),
        "the second is not"
    );
    assert!(t.read("#94076784", Some("giant warg")), "a new id is");
}

#[test]
fn a_targetable_id_in_no_room_list_is_something_you_cannot_see() {
    // A hidden target: the room shows one creature; the game offers two
    // targets. The second is there and unseen.
    //
    // **The room fixture is the game's full idiom, and it had to be.** A
    // creature joins the roster only when a `<crtrStatus>` vouches for a
    // BOLDED `room objs` link (`state/creatures.rs:11-26`) -- so an unbolded
    // link, and a bolded one with no tag, both leave 111 unregistered and
    // reported as hidden.
    let wire = concat!(
        "<component id='room objs'>You also see a ",
        "<pushBold/><a exist=\"111\" noun=\"kobold\">kobold</a><popBold/>.",
        "<crtrStatus exist=\"111\" inferior=\"1\"/></component>\n",
        r##"<dialogData id='combat'><dropDownBox id='dDBTarget' value="kobold" content_value="#111,#222"/></dialogData>"##,
        "\n",
    );
    let state = fed(wire);
    assert_eq!(
        state.hidden_targets(),
        [222],
        "the id the room never mentioned"
    );
}

#[test]
fn nothing_is_hidden_when_the_room_accounts_for_every_target() {
    let wire = concat!(
        "<component id='room objs'>You also see a ",
        "<pushBold/><a exist=\"111\" noun=\"kobold\">kobold</a><popBold/>.",
        "<crtrStatus exist=\"111\" inferior=\"1\"/></component>\n",
        r##"<dialogData id='combat'><dropDownBox id='dDBTarget' value="kobold" content_value="#111"/></dialogData>"##,
        "\n",
    );
    assert!(fed(wire).hidden_targets().is_empty());
}

#[test]
fn another_dropdown_in_the_same_dialog_is_not_the_target() {
    // `dDBAmmo` and `dDBStance` arrive in the SAME `combat` dialog -- MEASURED
    // 319 and 102 in one session. Reading any dropdown as the target would
    // make the ammo selection a creature.
    let wire = concat!(
        r#"<dialogData id='combat'><dropDownBox id='dDBAmmo' value="none" "#,
        r#"content_value="clear"/></dialogData>"#,
        "\n",
    );
    let state = fed(wire);
    assert!(
        !state.targeting.is_stated(),
        "the ammo dropdown was read as the target list"
    );
}

#[test]
fn a_reconnect_forgets_what_you_could_attack() {
    let mut state = fed(WARG);
    assert!(state.targeting.is_stated(), "guard");
    state.invalidate_for_reconnect();
    assert!(!state.targeting.is_stated());
    assert_eq!(state.targeting.current(), None);
}

#[test]
fn a_cast_time_is_read_and_is_not_the_action_roundtime() {
    // The cast time is kept beside the roundtime: they run at once and
    // expire independently.
    let state = fed("<castTime value='1788719145'/><roundTime value='1788719100'/>\n");
    assert_eq!(state.cast_time_ends, Some(1_788_719_145));
    assert_eq!(state.roundtime_ends, Some(1_788_719_100));
}

#[test]
fn both_roundtimes_survive_a_reconnect_and_the_preparation_does_not() {
    // The server enforces both roundtimes across the gap: each end is an
    // absolute server time, and clearing one would say "not in roundtime"
    // during a live one. A spell's preparation is gone with the connection.
    let mut state = fed(
        "<castTime value='1788719145'/><roundTime value='1788719100'/><spell exist='spell'>Tangleweed</spell>\n",
    );
    assert!(state.prepared.is_some(), "guard");
    state.invalidate_for_reconnect();
    assert_eq!(state.cast_time_ends, Some(1_788_719_145));
    assert_eq!(state.roundtime_ends, Some(1_788_719_100));
    assert_eq!(state.prepared, None);
}
