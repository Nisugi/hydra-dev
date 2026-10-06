//! The editor: a highlight chosen from the list comes into the form whole
//! and is saved as it was; the list's switches ask for a switch; a new one
//! is saved under its name.

use std::cell::RefCell;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_ui::highlight::{HighlightFile, Rule, Say};

use super::{Asked, Draft, Editor};

fn bob() -> Rule {
    Rule {
        category: "Friends".to_owned(),
        text: Some("Bob".to_owned()),
        case_sensitive: true,
        whole_word: true,
        color: Some("#ecc013".to_owned()),
        background: Some("#311c1c".to_owned()),
        sound: Some("ding.wav".to_owned()),
        alert: Some(Say::Line(true)),
        notify: Some(Say::Words("Bob is here".to_owned())),
        cooldown: Some(10.0),
        characters: vec!["Ashryn".to_owned(), "GS3:Dicate".to_owned()],
        origin: Some("Wrayth: 70682.xml".to_owned()),
        ..Rule::default()
    }
}

#[test]
fn the_form_holds_every_part_of_a_highlight() {
    assert_eq!(Draft::of("Bob", &bob()).rule(), bob());
    let pattern = Rule {
        regex: Some(r"^\[LNet\]".to_owned()),
        line: true,
        squelch: true,
        off: true,
        ..Rule::default()
    };
    assert_eq!(Draft::of("lnet", &pattern).rule(), pattern);
    assert_eq!(Draft::default().rule().category, "General");
    // A timer: up message, default duration, the number caught, down.
    let stun = Rule {
        regex: Some(r"stunned(?: for (\d+) rounds)?".to_owned()),
        timer: Some("stun".to_owned()),
        seconds: Some(10),
        caught: Some("$1".to_owned()),
        times: Some(5),
        down: Some("You shake off the stun".to_owned()),
        list: Some("debuff".to_owned()),
        ..Rule::default()
    };
    assert_eq!(Draft::of("stun", &stun).rule(), stun);
}

/// Draw `editor` over `file`, doing `then` to the harness after a first
/// frame; what it asked.
fn shown(editor: &mut Editor, file: &HighlightFile, then: &[&str]) -> Vec<Asked> {
    let asked = RefCell::new(Vec::new());
    let mut harness = Harness::builder()
        .with_size((1000.0, 680.0))
        .build_ui(|ui| asked.borrow_mut().extend(editor.show(ui, file)));
    harness.run();
    for label in then {
        harness.get_by_label(label).click();
        harness.run();
    }
    drop(harness);
    asked.into_inner()
}

#[test]
fn a_highlight_chosen_from_the_list_is_saved_as_it_was() {
    let mut file = HighlightFile::default();
    file.rules.insert("Bob".to_owned(), bob());
    let mut editor = Editor::default();
    let asked = shown(&mut editor, &file, &["Friends (1)", "Bob", "Save"]);
    assert_eq!(
        asked,
        [Asked::Save {
            was: Some("Bob".to_owned()),
            name: "Bob".to_owned(),
            rule: Box::new(bob()),
        }]
    );
    let asked = shown(&mut editor, &file, &["Remove"]);
    assert_eq!(asked, [Asked::Remove("Bob".to_owned())]);
}

/// Switched off in the list while it is in the form, a highlight saved
/// from the form stays off.
#[test]
fn a_switch_in_the_list_is_kept_by_the_form() {
    let mut editor = Editor {
        chosen: Some("Bob".to_owned()),
        draft: Draft::of("Bob", &bob()),
        ..Editor::default()
    };
    assert_eq!(
        editor.switched("Bob", false),
        Asked::Switch("Bob".to_owned(), false)
    );
    assert!(editor.draft.rule().off);
    // Another highlight's switch leaves the form alone.
    editor.switched("Dicate", true);
    assert!(editor.draft.rule().off);
}

#[test]
fn a_new_highlight_is_saved_under_its_name() {
    let mut editor = Editor::default();
    editor.draft.name = "Nisugi".to_owned();
    editor.draft = Draft::of(
        "Nisugi",
        &Rule {
            text: Some("Nisugi".to_owned()),
            ..Rule::default()
        },
    );
    let asked = shown(&mut editor, &HighlightFile::default(), &["Save"]);
    let [Asked::Save { was, name, rule }] = asked.as_slice() else {
        panic!("{asked:?}");
    };
    assert_eq!((was, name.as_str()), (&None, "Nisugi"));
    assert_eq!(rule.text.as_deref(), Some("Nisugi"));
}

#[test]
fn the_editor_as_drawn() {
    let mut file = HighlightFile::default();
    file.rules.insert("Bob".to_owned(), bob());
    file.rules.insert(
        "[LNet]-".to_owned(),
        Rule {
            category: "Wrayth strings".to_owned(),
            text: Some("[LNet]-".to_owned()),
            color: Some("#ff8000".to_owned()),
            line: true,
            ..Rule::default()
        },
    );
    let mut editor = Editor {
        filter: "b".to_owned(),
        ..Editor::default()
    };
    editor.chosen = Some("Bob".to_owned());
    editor.draft = Draft::of("Bob", &bob());
    editor.draft.test = "[LNet]-GSIV:Bob: \"hello\"".to_owned();
    let mut harness = Harness::builder()
        .with_size((1000.0, 680.0))
        .build_ui(|ui| {
            let _ = editor.show(ui, &file);
        });
    harness.run();
    crate::fixture::picture(&mut harness, "highlight_editor");
}
