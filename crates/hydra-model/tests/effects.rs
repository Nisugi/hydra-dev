//! Effects: a real refill of all four dialogs through the parser into the
//! model, then the rules.
//!
//! `effect_dialogs.xml` from `hydra-protocol/tests/fixtures` (provenance in
//! its `FIXTURES.md`) carries no prompt; the tests add one to date it.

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
fn dialogs() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hydra-protocol/tests/fixtures/effect_dialogs.xml");
    std::fs::read_to_string(path).expect("the file is read")
}

const PROMPT: &str = "<prompt time=\"1000\">&gt;</prompt>";

mod golden {
    use super::*;

    #[test]
    fn every_dialog_lands_in_one_collection() {
        let state = fold(&format!("{}\n{PROMPT}", dialogs()));
        let effects = &state.effects;
        assert_eq!(
            effects.get("101").map(|e| e.text.as_str()),
            Some("Spirit Warding I")
        );
        assert_eq!(
            effects.get("101").map(|e| e.category.as_str()),
            Some("Active Spells")
        );
        assert_eq!(
            effects.get("506").map(|e| e.category.as_str()),
            Some("Buffs")
        );
        assert_eq!(
            effects.get("183711406").map(|e| e.text.as_str()),
            Some("Vulnerable")
        );
        assert_eq!(
            effects.get("19032922").map(|e| e.category.as_str()),
            Some("Cooldowns")
        );
        for dialog in ["Active Spells", "Buffs", "Debuffs", "Cooldowns"] {
            assert!(effects.saw_category(dialog), "{dialog}");
        }
    }

    #[test]
    fn an_effect_ends_its_time_after_the_prompt() {
        // Celerity: `time='00:01:44'`, 104 seconds.
        let state = fold(&format!("{}\n{PROMPT}", dialogs()));
        assert_eq!(state.effects.get("506").and_then(|e| e.ends_at), Some(1104));
        assert_eq!(state.effects.remaining("506", 1004), Some(100));
        assert_eq!(state.effects.active("506", 1103), Some(true));
        assert_eq!(
            state.effects.active("506", 1104),
            Some(false),
            "listed, and over"
        );
    }

    #[test]
    fn effects_are_not_gauges() {
        let state = fold(&format!("{}\n{PROMPT}", dialogs()));
        assert!(state.vitals.is_empty());
    }
}

#[test]
fn a_refill_waits_for_the_next_prompt_for_its_time() {
    let state = fold(
        "<prompt time=\"500\">&gt;</prompt>\n\
<dialogData id='Buffs'><progressBar id='506' value='100' text=\"Celerity\" time='00:01:44'/></dialogData>",
    );
    assert_eq!(
        state.effects.get("506").and_then(|e| e.ends_at),
        None,
        "not the last prompt's"
    );
    assert_eq!(state.effects.remaining("506", 0), Some(104));
    assert_eq!(state.effects.active("506", 0), Some(true));
}

#[test]
fn a_clear_empties_its_own_dialog_only() {
    let state = fold(&format!(
        "{}\n{PROMPT}\n<dialogData id='Buffs' clear='t'></dialogData>",
        dialogs()
    ));
    assert!(state.effects.in_category("Buffs").next().is_none());
    assert!(
        state.effects.get("19032922").is_some(),
        "the cooldown stays"
    );
}

#[test]
fn an_unlisted_effect_is_none() {
    assert_eq!(GameState::default().effects.active("515", 0), None);
}
