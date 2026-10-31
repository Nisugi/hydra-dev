//! The Streams page: a rule chosen comes into the form whole and is saved
//! as it was; what it asks is made to the rules, refused when the rule it
//! names has moved; a rule made from a line comes in new, tried on the line.

use std::cell::RefCell;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use hydra_session::stream_rules::{Rule, Rules};
use hydra_ui::{RunLink, StyledRun};

use super::{Asked, Brought, Draft, Editor, send_to};

fn howls() -> Rule {
    Rule {
        text: Some("howl | shiver".to_owned()),
        regex: None,
        ..Rule::like(Some("main"), "", &[], "ambients")
    }
}

fn named(rule: Rule, name: &str) -> Rule {
    Rule {
        name: name.to_owned(),
        ..rule
    }
}

#[test]
fn the_form_holds_every_part_of_a_rule() {
    assert_eq!(Draft::of(&Rule::fighting()).rule(), Rule::fighting());
    let every = Rule {
        name: "Every part".to_owned(),
        text: None,
        regex: Some(r"^A .+ howls".to_owned()),
        from: None,
        fighting: true,
        looting: false,
        commands: None,
        setup: None,
        marked: true,
        creature: vec!["ambient".to_owned(), "spell_prep".to_owned()],
        to: "noise".to_owned(),
        copy: true,
        off: true,
    };
    assert_eq!(Draft::of(&every).rule(), every);
    assert_eq!(Draft::of(&howls()).rule(), howls());
    let fresh = Draft::default().rule();
    assert_eq!(
        (fresh.from.as_deref(), fresh.text, fresh.regex),
        (Some("main"), None, None),
        "a new rule is for the story's lines"
    );
}

/// The sentence under a rule's name says what it does: where its lines
/// come from, what it asks of them, and where they go.
#[test]
fn the_sentence_says_what_a_rule_does() {
    assert_eq!(
        Draft::of(&Rule::fighting()).sentence(),
        "Lines from the story, while there is fighting, go to combat as well."
    );
    assert_eq!(
        Draft::of(&named(howls(), "Howls")).sentence(),
        "Lines from the story, holding \"howl\" or \"shiver\", go to Ambients."
    );
    let creature = Rule {
        creature: vec!["spell_prep".to_owned()],
        from: None,
        off: true,
        ..Rule::like(None, "", &[], "thoughts")
    };
    let creature = Rule {
        regex: None,
        ..creature
    };
    assert_eq!(
        Draft::of(&creature).sentence(),
        "Off. Lines from any stream, that are a creature's spell prep, go to Thoughts."
    );
    assert_eq!(
        Draft::default().sentence(),
        "Lines from the story go nowhere yet: name the stream to put them in."
    );
}

/// What the page asks is made to the rules: a new rule first, one chosen
/// in its place, switched, moved and taken away; a rule that has moved or
/// been renamed meanwhile is not changed, and one that cannot be used is
/// not saved.
#[test]
fn what_is_asked_is_made_to_the_rules() {
    let mut rules = Rules::default();
    let howls = named(howls(), "Howls");
    let save = |at: Option<(usize, &str)>, rule: &Rule| Asked::Save {
        at: at.map(|(at, name)| (at, name.to_owned())),
        rule: Box::new(rule.clone()),
    };
    assert_eq!(
        save(None, &howls).made(&mut rules),
        Ok("Howls saved.".to_owned())
    );
    assert_eq!(
        rules.rules,
        [howls.clone(), Rule::fighting(), Rule::looting()]
    );
    let louder = named(howls.clone(), "Louder");
    assert_eq!(
        save(Some((0, "Howls")), &louder).made(&mut rules),
        Ok("Louder saved.".to_owned())
    );
    assert_eq!(rules.rules[0].name, "Louder");
    assert!(
        save(Some((1, "Louder")), &louder).made(&mut rules).is_err(),
        "not there"
    );
    let unplaced = Rule {
        to: String::new(),
        ..louder.clone()
    };
    assert!(
        save(None, &unplaced)
            .made(&mut rules)
            .is_err_and(|why| why.starts_with("Not saved: it puts lines in no stream"))
    );
    assert!(
        save(None, &named(louder.clone(), " "))
            .made(&mut rules)
            .is_err()
    );
    assert_eq!(
        Asked::Move(0, "Louder".to_owned(), false).made(&mut rules),
        Ok("Louder is tried 2nd now.".to_owned())
    );
    assert_eq!(rules.rules[1].name, "Louder");
    assert_eq!(
        Asked::Move(1, "Louder".to_owned(), false).made(&mut rules),
        Ok("Louder is tried 3rd now.".to_owned())
    );
    assert!(
        Asked::Move(2, "Louder".to_owned(), false)
            .made(&mut rules)
            .is_err(),
        "last already"
    );
    assert_eq!(
        Asked::Switch(0, "Combat".to_owned(), false).made(&mut rules),
        Ok("Combat off.".to_owned())
    );
    assert!(rules.rules[0].off);
    assert_eq!(
        Asked::Remove(2, "Louder".to_owned()).made(&mut rules),
        Ok("Louder taken away.".to_owned())
    );
    assert_eq!(rules.rules.len(), 2);
}

/// The form follows the rule it was on: saved new, it is the first;
/// moved, it moves; another taken away above it, it moves up; taken away,
/// the form starts a new one.
#[test]
fn the_form_follows_its_rule() {
    let mut editor = Editor::default();
    let howls = named(howls(), "Howls");
    editor.done(&Asked::Save {
        at: None,
        rule: Box::new(howls.clone()),
    });
    assert_eq!(editor.chosen, Some((0, "Howls".to_owned())));
    editor.done(&Asked::Move(0, "Howls".to_owned(), false));
    assert_eq!(editor.chosen, Some((1, "Howls".to_owned())));
    editor.done(&Asked::Move(0, "Combat".to_owned(), false));
    assert_eq!(
        editor.chosen,
        Some((0, "Howls".to_owned())),
        "swapped with it"
    );
    editor.done(&Asked::Switch(0, "Howls".to_owned(), false));
    assert!(editor.draft.off);
    editor.done(&Asked::Remove(0, "Howls".to_owned()));
    assert_eq!(editor.chosen, None);
    assert_eq!(editor.draft, Draft::default());
}

/// Draw `editor` over `rules`, clicking each of `then` after a first frame;
/// what it asked, and whether each of `said` was on the page at the end.
fn shown(
    editor: &mut Editor,
    rules: &Rules,
    then: &[&str],
    said: &[&str],
) -> (Vec<Asked>, Vec<bool>) {
    let asked = RefCell::new(Vec::new());
    let mut harness = Harness::builder()
        .with_size((1000.0, 760.0))
        .build_ui(|ui| asked.borrow_mut().extend(editor.show(ui, rules)));
    harness.run();
    for label in then {
        harness.get_by_label(label).click();
        harness.run();
    }
    let found = said
        .iter()
        .map(|text| harness.query_by_label(text).is_some())
        .collect();
    drop(harness);
    (asked.into_inner(), found)
}

/// A rule chosen from the list comes into the form and is saved as it
/// was, in its place; it is moved from the form.
#[test]
fn a_rule_chosen_from_the_list_is_saved_as_it_was() {
    let howls = named(howls(), "Howls");
    let rules = Rules {
        loot_given: true,
        rules: vec![Rule::fighting(), howls.clone()],
    };
    let mut editor = Editor::default();
    let (asked, _) = shown(&mut editor, &rules, &["Howls", "Save", "Move up"], &[]);
    assert_eq!(
        asked,
        [
            Asked::Save {
                at: Some((1, "Howls".to_owned())),
                rule: Box::new(howls),
            },
            Asked::Move(1, "Howls".to_owned(), true),
        ]
    );
}

/// A rule made from a line takes the names the game linked in it and its
/// numbers loosely; brought to the page it is a new rule, tried on the
/// line, and saved first.
#[test]
fn a_rule_made_from_a_line_is_brought_in_new() {
    let warg = StyledRun {
        link: Some(RunLink::Object {
            exist: "1".to_owned(),
            noun: "warg".to_owned(),
            coord: None,
        }),
        ..StyledRun::plain("grey warg")
    };
    let runs = [
        StyledRun::plain("A "),
        warg,
        StyledRun::plain(" howls 3 times."),
    ];
    let brought = Brought::of(Some("main"), &runs, "ambients");
    assert_eq!(brought.line, "A grey warg howls 3 times.");
    assert_eq!(
        brought.rule.regex.as_deref(),
        Some(r"^.+? howls [\d,]+ times\.$")
    );
    assert_eq!(brought.rule.from.as_deref(), Some("main"));
    let rules = Rules::default();
    let mut editor = Editor::default();
    editor.brought(brought.clone());
    let (asked, found) = shown(
        &mut editor,
        &rules,
        &["Save"],
        &["Its words find this line."],
    );
    assert_eq!(found, [true], "tried on the line");
    assert_eq!(
        asked,
        [Asked::Save {
            at: None,
            rule: Box::new(brought.rule),
        }]
    );
}

/// *Send lines like this to* offers every stream but the line's own, the
/// player's own streams after the game's, and one to name.
#[test]
fn a_line_is_offered_every_stream_but_its_own() {
    let picked = RefCell::new(Vec::new());
    let own = ["combat".to_owned(), "ambients".to_owned()];
    let mut harness = Harness::builder().with_size((300.0, 600.0)).build_ui(|ui| {
        picked
            .borrow_mut()
            .extend(send_to(ui, Some("thoughts"), &own));
    });
    harness.run();
    assert!(harness.query_by_label("Thoughts").is_none(), "its own");
    assert_eq!(harness.query_all_by_label("Ambients").count(), 1, "once");
    for label in ["combat", "A stream of your own..."] {
        harness.get_by_label(label).click();
        harness.run();
    }
    drop(harness);
    assert_eq!(picked.into_inner(), ["combat".to_owned(), String::new()]);
}
