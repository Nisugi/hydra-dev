//! Vitals, roundtime and stance: real captures through the parser into the
//! model, then the rules.
//!
//! Fixtures from `hydra-protocol/tests/fixtures` (provenance in its
//! `FIXTURES.md`): `vitals.xml` and `m2_model.xml` for the gauges,
//! `vitals_secondary.xml` and `m2_model.xml` for stance, `combat_exchange.xml`
//! for a roundtime with the prompt that dates it.

use hydra_model::{GameState, Vital};
use hydra_protocol::Parser;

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

mod golden {
    use super::*;

    #[test]
    fn the_four_gauges_with_their_amounts() {
        let state = fixture("m2_model.xml");
        assert_eq!(state.health().and_then(Vital::amount), Some((190, 190)));
        assert_eq!(state.mana().and_then(Vital::amount), Some((208, 208)));
        assert_eq!(state.stamina().and_then(Vital::amount), Some((150, 150)));
        assert_eq!(state.spirit().and_then(Vital::amount), Some((10, 10)));
    }

    #[test]
    fn the_last_reading_of_a_gauge_is_the_one_kept() {
        // `vitals.xml` carries mana at 431/431 and then 381/431.
        let mana = fixture("vitals.xml").mana();
        assert_eq!(mana.map(|m| m.percent), Some(88));
        assert_eq!(mana.and_then(Vital::amount), Some((381, 431)));
    }

    #[test]
    fn the_stance_is_read_from_either_window() {
        let state = fixture("vitals_secondary.xml");
        assert_eq!(state.character.stance.as_deref(), Some("guarded (80%)"));
        assert_eq!(state.character.stance_percent, Some(80));
        let state = fixture("m2_model.xml");
        assert_eq!(state.character.stance.as_deref(), Some("defensive (100%)"));
        assert_eq!(state.vital("pbarStance"), None, "the stance is not a gauge");
    }

    #[test]
    fn a_roundtime_is_measured_against_the_prompts_clock() {
        // `<roundTime value='1788293730'/>` then `<prompt time="1788293729">`.
        let state = fixture("combat_exchange.xml");
        assert_eq!(state.roundtime_ends, Some(1_788_293_730));
        assert_eq!(state.game_time(), Some(1_788_293_729));
        assert_eq!(state.roundtime_remaining_after(0), Some(1));
        assert_eq!(state.roundtime_remaining_after(1), Some(0));
        assert_eq!(state.prompt.as_deref(), Some("HR>"));
    }
}

fn minivitals(bars: &str) -> GameState {
    fold(&format!("<dialogData id='minivitals'>{bars}</dialogData>"))
}

#[test]
fn the_games_own_percent_is_kept() {
    let state = minivitals("<progressBar id='health' value='95' text='health 213/223'/>");
    assert_eq!(
        state.health(),
        Some(Vital {
            percent: 95,
            current: Some(213),
            max: Some(223)
        })
    );
}

#[test]
fn negative_health_keeps_its_sign() {
    let state = minivitals("<progressBar id='health' value='0' text='health -10/125'/>");
    assert_eq!(state.health().and_then(Vital::amount), Some((-10, 125)));
}

#[test]
fn a_label_only_bar_states_no_amount() {
    let state = minivitals("<progressBar id='spirit' value='40' text='numbed'/>");
    assert_eq!(state.spirit().and_then(Vital::amount), None);
    assert_eq!(state.spirit().map(|s| s.percent), Some(40));
}

#[test]
fn a_gauge_never_told_is_none() {
    assert_eq!(GameState::default().health(), None);
}

#[test]
fn an_appraised_targets_health_is_not_the_characters() {
    let state = fold(
        "<dialogData id='injuries'><progressBar id='health2' value='99'/></dialogData>\n\
<dialogData id=\"injuries-10070682\"><progressBar id='health2' value='12'/></dialogData>",
    );
    assert_eq!(state.vital("health2").map(|v| v.percent), Some(99));
}

#[test]
fn a_cast_time_is_apart_from_the_roundtime() {
    let state = fold("<castTime value=\"1789775824\"/><prompt time=\"1789775821\">C&gt;</prompt>");
    assert_eq!(state.casttime_remaining_after(0), Some(3));
    assert_eq!(state.casttime_remaining_after(5), Some(0), "never negative");
    assert_eq!(state.roundtime_remaining_after(0), Some(0), "no roundtime");
}

#[test]
fn time_left_is_unknown_until_a_prompt_sets_the_clock() {
    let state = fold("<roundTime value='1789775824'/>");
    assert_eq!(state.roundtime_remaining_after(0), None);
}
