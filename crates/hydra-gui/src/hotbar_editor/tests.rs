//! The editor: a bar chosen from the list comes into the form; a slot
//! filled with a macro, or emptied; saved where the form says.

use std::cell::RefCell;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_ui::condition::Flags;
use hydra_ui::hotbar::{Button, HotbarFile};
use hydra_ui::macros::MacroFile;

use super::*;

const COMBAT: &str = r#"
[[bars]]
name = "combat"
columns = 3

[[bars.buttons]]
id = "attack"
macro = "attack"

[[bars.buttons]]
id = "tremors"
macro = "tremors"
"#;

const MACROS: &str = r##"
[[macros]]
name = "attack"
commands = "attack"

[[macros]]
name = "tremors"
commands = "incant 909"
label = "Tremors"

[[macros.states]]
when = { type = "vital", vital = "health", cmp = "<", value = 50 }
style = { bg = "#802020" }

[[macros]]
name = "barrage"
commands = "weapon barrage"
"##;

fn combat() -> Bar {
    HotbarFile::parse(COMBAT).unwrap().bars.remove(0)
}

fn macros() -> MacroFile {
    MacroFile::parse(MACROS).unwrap()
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

/// Draw `editor` over the combat bar, clicking `then` in turn, the last of
/// each label drawn: what it asked.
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
                macros: macros(),
                character: Some("Ashryn"),
                world: Some(&world),
                folder: Folder::default(),
            };
            asked.borrow_mut().extend(editor.show(ui, &view));
        });
    harness.run();
    for label in then {
        // The preview draws a button's label too: the grid's is last.
        let found = harness.get_all_by_label(label).last().expect(label);
        found.click();
        harness.run();
    }
    drop(harness);
    asked.into_inner()
}

/// An empty slot picked and given a macro is saved with the bar, in that
/// slot; the others stay where they were.
#[test]
fn a_slot_given_a_macro_is_saved_with_the_bar() {
    let mut editor = Editor::default();
    shown(&mut editor, &["combat  [every]", "empty"]);
    assert_eq!(editor.slot, Some(2), "the empty slot picked");
    fill(&mut editor.draft, 2, Some("barrage".to_owned()));
    let asked = shown(&mut editor, &["Save bar"]);
    let [Asked::Save { bar, own, was }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (*own, was.as_ref()),
        (false, Some(&("combat".to_owned(), false)))
    );
    let placed: Vec<(Option<&str>, Option<u16>)> = bar
        .buttons
        .iter()
        .map(|button| (button.macro_name.as_deref(), button.slot))
        .collect();
    assert_eq!(
        placed,
        [
            (Some("attack"), Some(0)),
            (Some("tremors"), Some(1)),
            (Some("barrage"), Some(2)),
        ]
    );
}

/// A slot emptied takes its button off the bar; the rest keep their
/// slots.
#[test]
fn a_slot_emptied_takes_its_button_away() {
    let mut bar = combat();
    fill(&mut bar, 0, None);
    assert_eq!(bar.buttons.len(), 1);
    assert_eq!(bar.buttons[0].macro_name.as_deref(), Some("tremors"));
    assert_eq!(bar.buttons[0].slot, Some(1), "where it was");
    fill(&mut bar, 1, Some("barrage".to_owned()));
    assert_eq!(bar.buttons[0].macro_name.as_deref(), Some("barrage"));
    assert_eq!(bar.buttons[0].id, "barrage");
}

#[test]
fn a_new_bar_is_saved_for_the_character_alone() {
    let mut editor = Editor::default();
    shown(&mut editor, &["+ New bar"]);
    editor.own = true;
    editor.draft.buttons.push(Button {
        id: "attack".to_owned(),
        macro_name: Some("attack".to_owned()),
        ..Button::default()
    });
    let asked = shown(&mut editor, &["Save bar"]);
    let [Asked::Save { bar, own, was }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!((bar.name.as_str(), *own, was), ("bar", true, &None));
}

/// The form of a bar: its fields, its preview drawn from its macros, and
/// its slots, the spell's picked.
#[test]
fn the_editor_as_drawn() {
    let mut editor = Editor::default();
    shown(&mut editor, &["combat  [every]", "Tremors"]);
    assert_eq!(editor.slot, Some(1), "the spell's slot picked");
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
                macros: macros(),
                character: Some("Ashryn"),
                world: Some(&world),
                folder: Folder::default(),
            };
            let _ = editor.show(ui, &view);
        });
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
        id: "attack".to_owned(),
        macro_name: Some("attack".to_owned()),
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
