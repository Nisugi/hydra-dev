//! The command input: Enter sends, and the keys' actions walk and repeat
//! what was typed.

use super::*;
use crate::keys::Action;

/// Enter sends and clears; the history's actions walk back through what
/// was sent, and the sending ones send it again.
#[test]
fn enter_sends_and_the_history_walks_back() {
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
    let context = harness.ctx.clone();
    let mut walked = Vec::new();
    for action in [
        Action::HistoryBack,
        Action::HistoryBack,
        Action::HistoryForward,
        Action::HistoryForward,
    ] {
        assert_eq!(harness.state_mut().play.act(&context, action), None);
        walked.push(typed(&harness));
    }
    assert_eq!(walked, ["north", "look", "north", ""]);

    let play = &mut harness.state_mut().play;
    assert_eq!(
        play.act(&context, Action::RepeatLast).as_deref(),
        Some("north")
    );
    assert_eq!(
        play.act(&context, Action::RepeatSecondLast).as_deref(),
        Some("look")
    );
    assert_eq!(
        play.act(&context, Action::RepeatSecondLast).as_deref(),
        Some("look"),
        "a repeat is not typed, and changes no history"
    );
    assert_eq!(
        play.act(&context, Action::SendOrRepeat).as_deref(),
        Some("north"),
        "an empty line repeats"
    );
    play.fill("search");
    assert_eq!(
        play.act(&context, Action::SendOrRepeat).as_deref(),
        Some("search")
    );
    assert_eq!(
        play.act(&context, Action::RepeatSecondLast).as_deref(),
        Some("north"),
        "a line sent is typed"
    );
    play.fill("hide");
    assert_eq!(play.act(&context, Action::ClearInput), None);
    assert_eq!(play.input, "");
}

/// The input's own actions wait while another field has the keyboard, and
/// act while the input has it.
#[test]
fn another_field_with_the_keyboard_is_not_typing() {
    let mut harness = harness();
    harness.run();
    assert!(harness.state().play.typing(&harness.ctx));
    let other = egui::Id::new("another field");
    harness.ctx.memory_mut(|memory| memory.request_focus(other));
    assert!(!harness.state().play.typing(&harness.ctx));
}

/// Up keeps the line being typed, and down past the newest line gives it
/// back; sending starts the walk again from what is typed.
#[test]
fn walking_the_history_keeps_what_was_being_typed() {
    let context = egui::Context::default();
    let mut play = Play::new(0, "Ashryn", None, None);
    for line in ["look", "north"] {
        play.fill(line);
        assert_eq!(
            play.act(&context, Action::SendOrRepeat).as_deref(),
            Some(line)
        );
    }
    play.fill("get ge");
    let mut walked = Vec::new();
    for action in [
        Action::HistoryBack,
        Action::HistoryBack,
        Action::HistoryForward,
        Action::HistoryForward,
        Action::HistoryForward,
    ] {
        play.act(&context, action);
        walked.push(play.input.clone());
    }
    assert_eq!(walked, ["north", "look", "north", "get ge", "get ge"]);
    play.act(&context, Action::HistoryBack);
    play.act(&context, Action::ClearInput);
    play.act(&context, Action::HistoryForward);
    assert_eq!(play.input, "", "a line cleared is not given back");
}

/// What was sent is kept by the character's game and name, and a window
/// opened again, as after a restart, walks back through it; a repeat is
/// kept once, and another character keeps its own.
#[test]
fn the_history_is_kept_across_a_restart() {
    let dir = std::env::temp_dir().join(format!("hydra-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let prime = || Some("Prime".to_owned());
    let context = egui::Context::default();
    let mut play = Play::new(0, "Ashryn", prime(), Some(dir.clone()));
    for line in ["look", "north", "north"] {
        play.fill(line);
        play.act(&context, Action::SendOrRepeat);
    }
    assert_eq!(play.history_saves.finish(), None, "written");

    let mut again = Play::new(1, "Ashryn", prime(), Some(dir.clone()));
    let mut other = Play::new(2, "Brisa", prime(), Some(dir.clone()));
    let mut walked = Vec::new();
    for _ in 0..3 {
        again.act(&context, Action::HistoryBack);
        walked.push(again.input.clone());
    }
    assert_eq!(walked, ["north", "look", "look"], "a repeat kept once");
    assert_eq!(
        again.act(&context, Action::RepeatLast).as_deref(),
        Some("north"),
        "the repeating keys reach across the restart too"
    );
    other.act(&context, Action::HistoryBack);
    assert_eq!(other.input, "", "another character's is its own");
    let _ = std::fs::remove_dir_all(&dir);
}

/// As a line is typed, the rest of the newest line sent that begins so is
/// drawn after it; Tab takes it, and Enter sends only what was typed.
#[test]
fn the_ghost_of_the_newest_line_is_drawn_and_tab_takes_it() {
    let mut harness = harness();
    harness.run();
    for line in ["attack rat", "stance defensive"] {
        harness.get_by_role(Role::TextInput).type_text(line);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
    }
    harness.get_by_role(Role::TextInput).type_text("att");
    harness.run();
    harness.run();
    crate::fixture::picture(&mut harness, "input_ghost");
    let context = harness.ctx.clone();
    assert_eq!(
        harness.state_mut().play.act(&context, Action::TargetNext),
        None,
        "Tab finished the line, so it targets nothing"
    );
    assert_eq!(harness.state().play.input, "attack rat");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(
        harness.state().asked.last(),
        Some(&Asked::Send("attack rat".to_owned()))
    );
}

/// A Command line widget draws the command line inside its own window, so
/// it stays there once its window is pressed, as a drag to place it
/// begins; Enter sends as the window's foot does, which then has no line.
#[test]
fn a_command_line_widget_holds_the_command_line() {
    let mut harness = harness();
    let placed = harness
        .state_mut()
        .play
        .layout
        .as_mut()
        .map(|layout| layout.add_widget(Widget::Input, None))
        .expect("a layout");
    harness.run();
    assert_eq!(
        harness.query_all_by_role(Role::TextInput).count(),
        1,
        "one command line: the widget's, none at the foot"
    );
    let rect = harness
        .state()
        .play
        .shown_rects
        .iter()
        .find(|(id, _)| *id == placed)
        .map(|(_, rect)| *rect)
        .expect("the widget drawn");
    let field = harness.get_by_role(Role::TextInput).rect();
    assert!(rect.expand(1.0).contains_rect(field), "inside the widget");

    // A press on its window's title bar, as a drag to place it starts,
    // brings the window above everything else in its layer.
    let title = egui::pos2(rect.center().x, rect.min.y - 8.0);
    harness.drag_at(title);
    harness.run_steps(2);
    harness.drop_at(title);
    harness.run_steps(4);
    let field = harness.get_by_role(Role::TextInput).rect();
    assert_eq!(
        harness.ctx.layer_id_at(field.center()),
        harness.ctx.layer_id_at(title),
        "the line is its window's own, never under it"
    );

    harness.get_by_role(Role::TextInput).type_text("look");
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert_eq!(harness.state().asked, [Asked::Send("look".to_owned())]);
    assert_eq!(harness.state().play.input, "", "cleared once sent");
}
