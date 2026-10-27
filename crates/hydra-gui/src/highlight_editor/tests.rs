//! The editor: a highlight chosen from the list comes into the form whole
//! and is saved as it was; the list's switches ask for a switch; a new one
//! is saved under its name.

use std::cell::RefCell;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_ui::highlight::{HighlightFile, Mark, Rule, Say};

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
    let pictured = Rule {
        text: Some("pumpkin".to_owned()),
        picture: Some("ebon/pumpkin.png".to_owned()),
        ..Rule::default()
    };
    assert_eq!(
        Draft::of("pumpkin", &pictured).rule(),
        pictured,
        "its picture"
    );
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
    // A trigger: a condition, a rewrite, a move, a flag, a status, sends.
    let trigger = Rule {
        regex: Some(r"(\w+) attacks you".to_owned()),
        when: Some(hydra_ui::condition::Condition::Not {
            condition: Box::new(hydra_ui::condition::Condition::RtActive),
        }),
        substitute: Some("[$1 attacks]".to_owned()),
        flag: Some(Mark::Full {
            name: "fighting".to_owned(),
            seconds: Some(30),
            clear: false,
        }),
        status: Some(Mark::Named("Fight".to_owned())),
        send: Some("target $1\rattack $1".to_owned()),
        origin: Some("Wrayth: x.xml".to_owned()),
        approved: Some("target $1\rattack $1".to_owned()),
        ..Rule::default()
    };
    assert_eq!(Draft::of("trigger", &trigger).rule(), trigger);
    let alone = Rule {
        when: Some(hydra_ui::condition::Condition::RtActive),
        rearm: Some(10.0),
        flag: Some(Mark::Full {
            name: "busy".to_owned(),
            seconds: None,
            clear: true,
        }),
        ..Rule::default()
    };
    assert_eq!(Draft::of("alone", &alone).rule(), alone);
}

/// The sentence under a trigger's name says what it does: what it looks
/// for and on whom, each thing it does in the form's order, and what its
/// cooldown holds back; a form with nothing to look for says what it needs.
#[test]
fn the_sentence_says_what_a_trigger_does() {
    assert_eq!(
        Draft::of("Bob", &bob()).sentence(),
        "When the game says \"Bob\" (whole words, capitals as written), on Ashryn or \
         GS3:Dicate: colours the words, plays ding.wav, shows the line in a banner and sends \
         the notification \"Bob is here\". Its sound, banner and notification come at most \
         once every 10 s."
    );
    let answer = Rule {
        regex: Some(r"(\w+) attacks you".to_owned()),
        when: Some(hydra_ui::condition::Condition::RtActive),
        substitute: Some("[$1 attacks]".to_owned()),
        flag: Some(Mark::Full {
            name: "fighting".to_owned(),
            seconds: Some(30),
            clear: false,
        }),
        send: Some("target $1\rattack $1".to_owned()),
        ..Rule::default()
    };
    assert_eq!(
        Draft::of("answer", &answer).sentence(),
        "When a line matches the pattern \"(\\w+) attacks you\", while its condition holds: \
         writes \"[$1 attacks]\" in place of what it found, sets the flag fighting for 30 s \
         and sends \"target $1\" and \"attack $1\". Its commands come at most once every 3 s."
    );
    let whisper = Rule {
        text: Some("whispers to you".to_owned()),
        push: Some(Say::Line(true)),
        ..Rule::default()
    };
    assert!(
        Draft::of("whisper", &whisper)
            .sentence()
            .ends_with("pushes the line to your phone. Its push comes at most once every 3 s."),
        "{}",
        Draft::of("whisper", &whisper).sentence()
    );
    let stun = Rule {
        regex: Some(r"stunned(?: for (\d+) rounds)?".to_owned()),
        timer: Some("stun".to_owned()),
        seconds: Some(10),
        caught: Some("$1".to_owned()),
        times: Some(5),
        down: Some("You shake off the stun".to_owned()),
        ..Rule::default()
    };
    assert_eq!(
        Draft::of("stun", &stun).sentence(),
        "When a line matches the pattern \"stunned(?: for (\\d+) rounds)?\": starts the timer \
         \"stun\" for $1 \u{d7} 5 s (10 s when the line says none), which \"You shake off the \
         stun\" ends. Its timer comes at most once every 3 s."
    );
    let alone = Rule {
        when: Some(hydra_ui::condition::Condition::RtActive),
        flag: Some(Mark::Full {
            name: "busy".to_owned(),
            seconds: None,
            clear: true,
        }),
        ..Rule::default()
    };
    assert_eq!(
        Draft::of("alone", &alone).sentence(),
        "Each time its condition comes to hold: clears the flag busy."
    );
    let names = Rule {
        text: Some("Nisugi | Ashryn".to_owned()),
        ..Rule::default()
    };
    assert_eq!(
        Draft::of("names", &names).sentence(),
        "When the game says \"Nisugi\" or \"Ashryn\": nothing yet."
    );
    assert!(
        Draft::default()
            .sentence()
            .starts_with("It looks for nothing yet")
    );
}

/// Draw `editor` over `file`, doing `then` to the harness after a first
/// frame; what it asked.
fn shown(editor: &mut Editor, file: &HighlightFile, then: &[&str]) -> Vec<Asked> {
    let asked = RefCell::new(Vec::new());
    let mut harness = Harness::builder()
        .with_size((1000.0, 820.0))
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

/// A new trigger opens Find it alone, every other section folded and
/// saying it holds nothing; one chosen opens the sections it uses, each
/// summed up in its header. Volume comes with a sound, the cooldown with
/// something it holds back.
#[test]
fn the_sections_open_as_a_trigger_uses_them() {
    let mut file = HighlightFile::default();
    file.rules.insert("Bob".to_owned(), bob());
    let mut harness = Harness::builder()
        .with_size((1000.0, 900.0))
        .build_ui_state(
            |ui, (editor, file): &mut (Editor, HighlightFile)| {
                let _ = editor.show(ui, file);
            },
            (Editor::default(), file),
        );
    harness.run();
    assert!(harness.query_by_label("Look for").is_some(), "Find it open");
    for folded in ["Show it nothing", "Tell me nothing", "Do something nothing"] {
        assert!(harness.query_by_label(folded).is_some(), "{folded}");
    }
    for unseen in ["Colour", "Sound", "Send", "Volume", "Cooldown"] {
        assert!(harness.query_by_label(unseen).is_none(), "{unseen}");
    }
    let editor = &mut harness.state_mut().0;
    editor.chosen = Some("Bob".to_owned());
    editor.draft = Draft::of("Bob", &bob());
    harness.run();
    for header in [
        "Find it words Bob \u{b7} capitals count \u{b7} whole words \u{b7} for Ashryn, GS3:Dicate",
        "Show it Bob coloured",
        "Tell me ding.wav \u{b7} banner \u{b7} notification",
        "Do something nothing",
    ] {
        assert!(harness.query_by_label(header).is_some(), "{header}");
    }
    for shown in ["Colour", "Sound", "Volume", "Cooldown"] {
        assert!(harness.query_by_label(shown).is_some(), "{shown}");
    }
    assert!(
        harness.query_by_label("Send").is_none(),
        "Do something folded"
    );
}

/// Try it, under the pattern: what the pattern caught, `$1` first, and a
/// line it does not find said so, as the line is typed.
#[test]
fn try_it_says_what_the_pattern_caught() {
    let attacks = Rule {
        regex: Some(r"(\w+) attacks you".to_owned()),
        ..Rule::default()
    };
    let mut editor = Editor {
        draft: Draft::of("answer", &attacks),
        ..Editor::default()
    };
    editor.draft.test = "A kobold attacks you!".to_owned();
    let mut harness = Harness::builder()
        .with_size((1000.0, 760.0))
        .build_ui_state(
            |ui, (editor, file): &mut (Editor, HighlightFile)| {
                let _ = editor.show(ui, file);
            },
            (editor, HighlightFile::default()),
        );
    harness.run();
    assert!(harness.query_by_label("Caught: $1 \"kobold\"").is_some());
    harness.state_mut().0.draft.test = "A kobold waves.".to_owned();
    harness.run();
    assert!(
        harness
            .query_by_label("It does not match this line.")
            .is_some()
    );
    assert!(harness.query_by_label_contains("Caught").is_none());
}

/// New asks what kind of trigger: each kind listed with what it is for;
/// one chosen starts a new trigger ready for it, its own section open even
/// before it holds anything, and the sections of the last new trigger not
/// carried over.
#[test]
fn new_asks_what_kind() {
    let mut harness = Harness::builder()
        .with_size((1000.0, 900.0))
        .build_ui_state(
            |ui, (editor, file): &mut (Editor, HighlightFile)| {
                let _ = editor.show(ui, file);
            },
            (Editor::default(), HighlightFile::default()),
        );
    harness.run();
    let new = |harness: &mut Harness<'_, (Editor, HighlightFile)>, kind: &str| {
        harness.get_by_label("New").click();
        harness.run();
        harness.get_by_label(kind).click();
        harness.run();
    };
    harness.get_by_label("New").click();
    harness.run();
    for kind in super::Kind::ALL {
        assert!(
            harness.query_by_label(kind.name()).is_some(),
            "{}",
            kind.name()
        );
        assert!(
            harness.query_by_label(kind.about()).is_some(),
            "{}",
            kind.about()
        );
    }
    harness.get_by_label("Send a command").click();
    harness.run();
    assert!(
        harness.query_by_label("Send").is_some(),
        "Do something open"
    );
    assert!(harness.query_by_label("Colour").is_none(), "Show it folded");
    new(&mut harness, "Alert me");
    assert!(harness.query_by_label("Tell me banner").is_some());
    assert!(harness.query_by_label("Banner").is_some(), "Tell me open");
    assert!(
        harness.query_by_label("Send").is_none(),
        "Do something folded again"
    );
    new(&mut harness, "Watch my character");
    assert!(
        harness
            .query_by_label(
                "Each time its condition comes to hold: shows \"Health is low\" in a banner. \
                 Its banner comes at most once every 3 s."
            )
            .is_some()
    );
    assert!(
        harness.query_by_label("Every one of").is_none(),
        "one condition"
    );
    assert!(harness.query_by_label_contains("is under").is_none());
    new(&mut harness, "Colour words");
    let draft = &harness.state().0.draft;
    assert!(draft.rule().color.is_some(), "a colour on");
    assert!(harness.query_by_label("Colour").is_some(), "Show it open");
    assert!(
        harness.query_by_label("Banner").is_none(),
        "Tell me folded again"
    );
}

/// New's list of kinds, open over the editor.
#[test]
fn new_as_drawn() {
    let mut file = HighlightFile::default();
    file.rules.insert("Bob".to_owned(), bob());
    let mut editor = Editor::default();
    let mut harness = Harness::builder()
        .with_size((1000.0, 500.0))
        .build_ui(|ui| {
            let _ = editor.show(ui, &file);
        });
    harness.run();
    harness.get_by_label("New").click();
    harness.run();
    crate::fixture::picture(&mut harness, "highlight_new");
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
        .with_size((1000.0, 860.0))
        .build_ui(|ui| {
            let _ = editor.show(ui, &file);
        });
    harness.run();
    crate::fixture::picture(&mut harness, "highlight_editor");
}

/// The form of a trigger: its When open on a group of tests, one turned
/// over and one a group of its own, and what it does; tried on a line.
#[test]
fn a_trigger_as_drawn() {
    use hydra_ui::condition::{Cmp, Condition, VitalKind, VitalUnit};
    let trigger = Rule {
        regex: Some(r"(\w+) attacks you".to_owned()),
        when: Some(Condition::All {
            conditions: vec![
                Condition::Vital {
                    vital: VitalKind::Health,
                    cmp: Cmp::Gt,
                    value: 50,
                    unit: VitalUnit::Percent,
                },
                Condition::Not {
                    condition: Box::new(Condition::RtActive),
                },
                Condition::Any {
                    conditions: vec![Condition::Stance {
                        stance: "offensive".to_owned(),
                    }],
                },
            ],
        }),
        substitute: Some("[$1 attacks]".to_owned()),
        flag: Some(Mark::Full {
            name: "fighting".to_owned(),
            seconds: Some(30),
            clear: false,
        }),
        send: Some("target $1\rattack $1".to_owned()),
        ..Rule::default()
    };
    let mut file = HighlightFile::default();
    file.rules.insert("answer".to_owned(), trigger.clone());
    let mut editor = Editor {
        chosen: Some("answer".to_owned()),
        draft: Draft::of("answer", &trigger),
        ..Editor::default()
    };
    editor.draft.test = "A kobold attacks you!".to_owned();
    let mut harness = Harness::builder()
        .with_size((1000.0, 980.0))
        .build_ui(|ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let _ = editor.show(ui, &file);
            });
        });
    harness.run();
    crate::fixture::picture(&mut harness, "highlight_trigger");
}
