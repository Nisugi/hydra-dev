//! The command input: Enter sends, and up and down walk what was sent.
//! Moved out of `play/tests.rs` at its cap.

use super::*;

/// Enter sends and clears; up walks back through what was sent, down
/// forward, past the newest line giving back what was being typed.
#[test]
fn enter_sends_and_up_and_down_walk_the_history() {
    let mut harness = harness();
    harness.run();
    for line in ["look", "north"] {
        harness.get_by_role(Role::TextInput).type_text(line);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
    }
    assert_eq!(
        harness.state().asked,
        [
            Asked::Send("look".to_owned()),
            Asked::Send("north".to_owned())
        ]
    );
    let typed = |harness: &Harness<'_, Scene>| harness.state().play.input.clone();
    assert_eq!(typed(&harness), "", "cleared once sent");
    harness.get_by_role(Role::TextInput).type_text("get ge");
    harness.run();
    let mut walked = Vec::new();
    for key in [
        egui::Key::ArrowUp,
        egui::Key::ArrowUp,
        egui::Key::ArrowDown,
        egui::Key::ArrowDown,
    ] {
        harness.key_press(key);
        harness.run();
        walked.push(typed(&harness));
    }
    assert_eq!(walked, ["north", "look", "north", "get ge"]);
}
