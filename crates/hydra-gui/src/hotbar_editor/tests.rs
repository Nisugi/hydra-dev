//! The editor: a bar chosen from the list comes into the form; a state
//! added in one click; saved where the form says.

use std::cell::RefCell;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_ui::condition::{Condition, Flags};
use hydra_ui::hotbar::{Button, ButtonState, HotbarFile, Style};

use super::*;

const COMBAT: &str = r##"
[[bars]]
name = "combat"
columns = 3

[[bars.buttons]]
id = "attack"
label = "Attack"
command = "attack"

[[bars.buttons]]
id = "909"
label = "Tremors"
command = "incant 909"

[[bars.buttons.states]]
when = { type = "health", vital = "health", cmp = "<", value = 50 }
style = { bg = "#802020" }
"##;

fn combat() -> Bar {
    HotbarFile::parse(&COMBAT.replace("type = \"health\"", "type = \"vital\""))
        .unwrap()
        .bars
        .remove(0)
}

/// In roundtime at second 1000, hurt to 40%.
fn state() -> GameState {
    let mut state = GameState::default();
    state.apply(&Frame::Prompt {
        time: "1000".to_owned(),
        text: ">".to_owned(),
    });
    state.apply(&Frame::RoundTime { value: 1004 });
    state.vitals.insert(
        "health".to_owned(),
        hydra_model::state::vitals::Vital {
            percent: 40,
            current: Some(40),
            max: Some(100),
        },
    );
    state
}

/// Draw `editor` over the combat bar, clicking `then` in turn: what it
/// asked.
fn shown(editor: &mut Editor, then: &[&str]) -> Vec<Asked> {
    let (state, flags) = (state(), Flags::default());
    let world = World {
        state: &state,
        flags: &flags,
        statuses: &flags,
        unix: 0,
    };
    let asked = RefCell::new(Vec::new());
    let mut harness = Harness::builder()
        .with_size((1000.0, 900.0))
        .build_ui(|ui| {
            let view = View {
                bars: vec![(combat(), false)],
                macros: vec!["barrage".to_owned()],
                character: Some("Ashryn"),
                world: Some(&world),
                folder: Folder::default(),
            };
            asked.borrow_mut().extend(editor.show(ui, &view));
        });
    harness.run();
    for label in then {
        // The preview draws a button's label too: the form's is last.
        let found = harness.get_all_by_label(label).last().expect(label);
        found.click();
        harness.run();
    }
    drop(harness);
    asked.into_inner()
}

#[test]
fn a_state_added_in_one_click_is_saved_with_the_bar() {
    let mut editor = Editor::default();
    let asked = shown(
        &mut editor,
        &[
            "combat  [every]",
            "Attack",
            "+ Dim during roundtime",
            "Save bar",
        ],
    );
    let [Asked::Save { bar, own, was }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (*own, was.as_ref()),
        (false, Some(&("combat".to_owned(), false)))
    );
    assert_eq!(
        bar.buttons[0].states,
        [ButtonState {
            when: Condition::RtActive,
            style: Style {
                dim: true,
                ..Style::default()
            },
            countdown: Some(hydra_ui::hotbar::Countdown::Roundtime).into(),
            command: None,
        }]
    );
}

#[test]
fn a_new_bar_is_saved_for_the_character_alone() {
    let mut editor = Editor::default();
    shown(&mut editor, &["+ New bar"]);
    editor.own = true;
    editor.draft.buttons.push(Button {
        id: "look".to_owned(),
        label: "Look".to_owned(),
        command: "look".to_owned(),
        ..Button::default()
    });
    let asked = shown(&mut editor, &["Save bar"]);
    let [Asked::Save { bar, own, was }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!((bar.name.as_str(), *own, was), ("bar", true, &None));
}

#[test]
fn an_id_is_made_from_a_label_and_never_repeated() {
    let bar = combat();
    assert_eq!(
        button::unique_id(&bar, "Hide in shadows"),
        "hide-in-shadows"
    );
    assert_eq!(button::unique_id(&bar, "Attack"), "attack-2");
    assert_eq!(button::unique_id(&bar, " !! "), "button");
}

/// The form of a bar: its fields, its preview, the spell button chosen
/// with its state open, starred as it styles the button now, and what its
/// command suggests.
#[test]
fn the_editor_as_drawn() {
    let mut editor = Editor::default();
    shown(&mut editor, &["combat  [every]", "Tremors"]);
    let (state, flags) = (state(), Flags::default());
    let world = World {
        state: &state,
        flags: &flags,
        statuses: &flags,
        unix: 0,
    };
    let mut harness = Harness::builder()
        .with_size((1000.0, 900.0))
        .build_ui(|ui| {
            let view = View {
                bars: vec![(combat(), false)],
                macros: vec!["barrage".to_owned()],
                character: Some("Ashryn"),
                world: Some(&world),
                folder: Folder::default(),
            };
            let _ = editor.show(ui, &view);
        });
    harness.run();
    // The state's card opened, not Otherwise's.
    harness.get_all_by_label("Change").next().unwrap().click();
    harness.run();
    crate::fixture::picture(&mut harness, "hotbar_editor");
}

/// A new bar's name cleared to type another keeps the form, and a bar
/// with no name is never saved.
#[test]
fn a_new_bar_keeps_its_form_with_its_name_cleared() {
    let mut editor = Editor::default();
    shown(&mut editor, &["+ New bar"]);
    editor.draft.buttons.push(Button {
        id: "look".to_owned(),
        label: "Look".to_owned(),
        command: "look".to_owned(),
        ..Button::default()
    });
    editor.draft.name.clear();
    let asked = shown(&mut editor, &["Save bar"]);
    let [Asked::Save { bar, .. }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(bar.name, "");
    let mut hotbars = crate::hotbars::Hotbars::default();
    assert!(hotbars.save_bar(bar, false, None).is_err());
}
