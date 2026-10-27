//! Experience and encumbrance: real captures through the parser into the
//! model, then the rules.
//!
//! Fixtures from `hydra-protocol/tests/fixtures` (provenance in its
//! `FIXTURES.md`): `experience_report.xml` (an `experience` run at the level
//! cap, then the `encum` dialog), `character_info.xml` (the `expr` dialog with
//! every mind-bar attribute), `m2_model.xml` (training point labels),
//! `vitals_secondary.xml` (`encum` with a load).

use hydra_model::GameState;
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
    fn the_experience_report_at_the_level_cap() {
        let exp = fixture("experience_report.xml").character.experience;
        assert_eq!(exp.report_level, Some(100));
        assert_eq!(exp.fame, Some(140_102_815));
        assert_eq!(exp.experience, Some(12_736_530));
        assert_eq!(
            (exp.field_experience, exp.field_experience_max),
            (Some(0), Some(990))
        );
        assert_eq!(exp.ascension_experience, Some(0));
        assert_eq!(exp.recent_deaths, Some(1));
        assert_eq!(exp.total_experience, Some(12_736_530));
        assert_eq!(exp.deaths_sting.as_deref(), Some("None"));
        assert_eq!(exp.long_term_experience, Some(0));
        assert_eq!(exp.deeds, Some(6));
        assert_eq!(exp.until_training_point, Some(970));
        assert_eq!(exp.report_training, Some((428, 0)));
        assert_eq!(exp.until_level, None, "not printed at the cap");
    }

    #[test]
    fn the_encumbrance_dialog_after_it() {
        let encum = fixture("experience_report.xml").character.encumbrance;
        assert_eq!(encum.level.as_deref(), Some("None"));
        assert_eq!(encum.percent, Some(0));
        assert_eq!(
            encum.detail.as_deref(),
            Some("You are not encumbered enough to notice.")
        );
    }

    #[test]
    fn a_load_is_light() {
        let encum = fixture("vitals_secondary.xml").character.encumbrance;
        assert_eq!(encum.level.as_deref(), Some("Light"));
        assert_eq!(encum.percent, Some(10));
    }

    #[test]
    fn the_expr_dialog_with_every_mind_attribute() {
        let state = fixture("character_info.xml");
        let exp = &state.character.experience;
        assert_eq!(exp.level.as_deref(), Some("Level 100"));
        assert_eq!(exp.mind_state.as_deref(), Some("saturated"));
        assert_eq!(exp.mind_percent, Some(100));
        assert_eq!(
            (exp.field_experience, exp.field_experience_max),
            (Some(1445), Some(1403))
        );
        assert_eq!(exp.ascension_experience, Some(24_158_344));
        assert_eq!(exp.experience, Some(43_904_921));
        assert_eq!(exp.until_next, Some(79));
        assert_eq!(exp.fashlonae, Some(2));
        assert_eq!(exp.next_level.as_deref(), Some("43904921 experience"));
        assert_eq!(state.vital("mindState"), None, "experience is not a gauge");
        assert_eq!(state.vital("nextLvlPB"), None);
    }

    #[test]
    fn training_points_from_the_labels() {
        let exp = fixture("m2_model.xml").character.experience;
        assert!(exp.physical_training.is_some());
        assert!(exp.mental_training.is_some());
    }
}

const BELOW_CAP: &str = "          Level: 42                          Fame: 1,000\n\
     Experience: 2,000                  Field Exp: 10/800\n\
  Exp until lvl: 3,456\n\
<prompt time=\"1\">&gt;</prompt>";

#[test]
fn below_the_cap_the_report_says_how_far_to_the_next_level() {
    let exp = fold(BELOW_CAP).character.experience;
    assert_eq!(exp.until_level, Some(3456));
    assert_eq!(exp.until_training_point, None);
}

#[test]
fn a_chunk_without_fame_is_no_report() {
    let exp = fold("     Experience: 2,000\n<prompt time=\"1\">&gt;</prompt>")
        .character
        .experience;
    assert_eq!(exp.experience, None);
}

#[test]
fn a_gift_pulse_is_a_change_of_the_bars_text() {
    let bar = |text: &str| {
        format!(
            "<dialogData id='expr'><progressBar id='nextLvlPB' value='50' text='{text}'/></dialogData>"
        )
    };
    let state = fold(
        &[
            bar("100 experience"),
            bar("100 experience"),
            bar("150 experience"),
        ]
        .join("\n"),
    );
    assert_eq!(state.character.experience.gift_pulses, 2);
}

/// An instant absorb is summed from its line, and a brooch rub counted,
/// from a running state: what tells a lump from a pulse.
#[test]
fn an_instant_absorb_and_a_brooch_rub_are_counted() {
    let mut state = GameState::default();
    for frame in Parser::new().push_bytes(
        b"You trace the central orb of blue in your brooch and your fingertips begin to tingle as spiritual energy flows into you.  Within seconds, you feel Lumnis' Vigor course through your veins.\n\
          [You have instantly absorbed 869 experience points!]\n\
          <prompt time=\"1\">&gt;</prompt>\n\
          [You have instantly absorbed 1,200 experience points!]\n\
          <prompt time=\"2\">&gt;</prompt>\n",
    ) {
        state.apply(&frame);
    }
    let xp = &state.character.experience;
    assert_eq!(xp.instant_absorbed, 2069);
    assert_eq!(xp.instant_count, 2);
    assert_eq!(xp.brooch_rubs, 1);
}
