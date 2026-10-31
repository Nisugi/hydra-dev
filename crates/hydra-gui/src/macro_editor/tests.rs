//! The editor: a macro chosen from the list comes into the form; a new one
//! is saved where the form says; what the commands read as is said.

use std::cell::RefCell;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_model::GameState;
use hydra_protocol::Frame;
use hydra_ui::condition::{Cmp, Condition, Flags, VitalKind, VitalUnit};
use hydra_ui::macros::MacroFile;

use super::*;

const MACROS: &str = r#"
[[macros]]
name = "barrage"
commands = "stance off, rt, weapon barrage"
key = "F5"
set = 1
alias = "wb"
when = { type = "vital", vital = "stamina", cmp = ">=", value = 60, unit = "absolute" }

[[macros]]
name = "flee"
commands = "stance def\nhide"
"#;

fn macros() -> Vec<(MacroDef, bool)> {
    let file = MacroFile::parse(MACROS).unwrap();
    file.macros
        .into_iter()
        .map(|made| {
            let own = made.name == "flee";
            (made, own)
        })
        .collect()
}

/// In roundtime at second 1000.
fn state() -> GameState {
    let mut state = GameState::default();
    state.apply(&Frame::Prompt {
        time: "1000".to_owned(),
        text: ">".to_owned(),
    });
    state.apply(&Frame::RoundTime { value: 1004 });
    state
}

/// Draw `editor` over the macros, clicking `then` in turn: what it asked.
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
                macros: macros(),
                character: Some("Ashryn"),
                world: Some(&world),
                folder: crate::hotbar_editor::Folder::default(),
            };
            asked.borrow_mut().extend(editor.show(ui, &view));
        });
    harness.run();
    for label in then {
        let found = harness.get_all_by_label(label).last().expect(label);
        found.click();
        harness.run();
    }
    drop(harness);
    asked.into_inner()
}

/// A macro chosen comes into the form whole, and is saved back in place of
/// itself, its condition as the file had it.
#[test]
fn a_macro_chosen_is_saved_in_place_of_itself() {
    let mut editor = Editor::default();
    shown(&mut editor, &["barrage  [every]"]);
    assert_eq!(editor.draft.chain, "stance off, rt, weapon barrage");
    assert!(!editor.changed());
    editor.draft.chain = "stance off\nrt\nweapon barrage".to_owned();
    let asked = shown(&mut editor, &["Save macro"]);
    let [Asked::Save { made, own, was }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (*own, was.as_ref()),
        (false, Some(&("barrage".to_owned(), false)))
    );
    assert_eq!(made.chain, "stance off\nrt\nweapon barrage");
    assert_eq!(
        made.when,
        Some(Condition::Vital {
            vital: VitalKind::Stamina,
            cmp: Cmp::Ge,
            value: 60,
            unit: VitalUnit::Absolute,
        }),
        "the condition goes through the builder and back unchanged"
    );
    assert_eq!(made.alias.as_deref(), Some("wb"));
}

/// A new macro is the character's own, named so no macro's name is
/// repeated, and tried as the form has it.
#[test]
fn a_new_macro_is_the_characters_own_and_can_be_tried() {
    let mut editor = Editor::default();
    shown(&mut editor, &["+ New macro"]);
    assert_eq!((editor.draft.name.as_str(), editor.own), ("macro", true));
    editor.draft.chain = "look, s1, look".to_owned();
    let asked = shown(&mut editor, &["Try", "Save macro"]);
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(asked[0], Asked::Try("look, s1, look".to_owned()));
    let Asked::Save { made, own, was } = &asked[1] else {
        panic!("{asked:?}");
    };
    assert_eq!((made.name.as_str(), *own, was), ("macro", true, &None));
}

/// Commands that read wrong are said so under the box; ones that read are
/// read back as a sentence.
#[test]
fn the_commands_are_read_back_or_refused() {
    let mut editor = Editor::default();
    shown(&mut editor, &["flee  [own]"]);
    let (state, flags) = (state(), Flags::default());
    let world = World {
        state: &state,
        flags: &flags,
        statuses: &flags,
        unix: 0,
    };
    {
        let harness = drawn(&mut editor, &world);
        assert!(
            harness
                .query_by_label_contains("stance defensive, then hide")
                .is_some()
        );
    }
    editor.draft.chain = "s99".to_owned();
    {
        let harness = drawn(&mut editor, &world);
        assert!(harness.query_by_label_contains("Not run:").is_some());
    }
    shown(&mut editor, &["barrage  [every]"]);
    let mut harness = drawn(&mut editor, &world);
    crate::fixture::picture(&mut harness, "macro_editor");
}

/// `editor` drawn once over the macros in `world`.
fn drawn<'a>(editor: &'a mut Editor, world: &'a World<'a>) -> Harness<'a> {
    let mut harness = Harness::builder()
        .with_size((1000.0, 900.0))
        .build_ui(|ui| {
            let view = View {
                macros: macros(),
                character: Some("Ashryn"),
                world: Some(world),
                folder: crate::hotbar_editor::Folder::default(),
            };
            let _ = editor.show(ui, &view);
        });
    harness.run();
    harness
}

/// One test alone is kept as that test; a list emptied is no condition.
#[test]
fn the_builders_list_is_unwrapped() {
    let one = Condition::RtActive;
    assert_eq!(unwrapped(wrapped(one.clone())), Some(one));
    assert_eq!(
        unwrapped(Condition::All {
            conditions: Vec::new()
        }),
        None
    );
    let two = Condition::All {
        conditions: vec![Condition::RtActive, Condition::CtActive],
    };
    assert_eq!(unwrapped(wrapped(two.clone())), Some(two));
}

/// A new macro's name cleared to type another keeps the form and what it
/// holds: the form is not the "choose one" page while the name is empty.
#[test]
fn a_new_macro_keeps_its_form_with_its_name_cleared() {
    let mut editor = Editor::default();
    shown(&mut editor, &["+ New macro"]);
    editor.draft.chain = "attack".to_owned();
    editor.draft.name.clear();
    let asked = shown(&mut editor, &["Save macro"]);
    let [Asked::Save { made, .. }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!((made.name.as_str(), made.chain.as_str()), ("", "attack"));
}

/// "+ then" adds a timer after the macro's countdown, counted down when
/// the one before it is not running.
#[test]
fn a_countdown_takes_a_timer_after_it() {
    use hydra_ui::condition::{EffectCategory, NameMatch};
    use hydra_ui::hotbar::{Countdown, Countdowns};
    let mut editor = Editor::default();
    shown(&mut editor, &["+ New macro"]);
    editor.draft.chain = "incant 605".to_owned();
    editor.draft.countdown = Countdowns::from(Some(Countdown::Effect {
        category: EffectCategory::Buffs,
        name: "Barkskin".to_owned(),
        name_match: NameMatch::Contains,
    }));
    let asked = shown(&mut editor, &["Advanced", "+ then", "Save macro"]);
    let [Asked::Save { made, .. }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!(made.countdown.0.len(), 2, "{:?}", made.countdown);
}
