use egui::Vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hydra_ui::condition::{Condition, Flags};
use hydra_ui::settings::Value;

use super::{
    BY, By, CustomIndicator, NAME, TEST, THAN, Test, VALUE, WHEN, draw, passes, rows, set,
};
use crate::widget::EveryIndicator;

/// The keys of `rows`, in order, the headings' left out.
fn keys(custom: &CustomIndicator) -> Vec<String> {
    rows(Some(custom), &EveryIndicator::default())
        .into_iter()
        .map(|row| row.key)
        .filter(|key| !key.is_empty())
        .collect()
}

/// A custom indicator's page offers its name and which rule lights it,
/// then that rule's rows alone, then its look's; each is set from its row
/// and put back, and what does not read is refused.
#[test]
fn a_custom_indicators_rule_is_set_from_its_rows() {
    let look = [
        "indicator_drawn",
        "indicator_size",
        "indicator_hide",
        "indicator_faded",
        "indicator_grey",
    ];
    let mut custom = CustomIndicator::default();
    assert_eq!(
        keys(&custom),
        [NAME, BY, WHEN].into_iter().chain(look).collect::<Vec<_>>(),
        "a condition, at first"
    );

    let when = Condition::Indicator {
        id: "stunned".to_owned(),
        active: true,
    };
    let json = serde_json::to_string(&when).unwrap();
    set(&mut custom, NAME, Some("  Stunned too ")).unwrap();
    set(&mut custom, WHEN, Some(&json)).unwrap();
    assert_eq!(custom.name, "Stunned too", "trimmed");
    assert_eq!(custom.when, Some(when));
    let said = rows(Some(&custom), &EveryIndicator::default());
    assert_eq!(said[2].value, Value::Text(json));
    assert!(said[2].here);

    set(&mut custom, BY, Some("value")).unwrap();
    assert_eq!(
        keys(&custom),
        [NAME, BY, VALUE, TEST]
            .into_iter()
            .chain(look)
            .collect::<Vec<_>>(),
        "a game value: is set needs nothing to compare"
    );
    set(&mut custom, VALUE, Some(r#"["character","level"]"#)).unwrap();
    set(&mut custom, TEST, Some("more")).unwrap();
    assert!(
        set(&mut custom, THAN, Some("forty")).is_err(),
        "not a number"
    );
    set(&mut custom, THAN, Some(" 40 ")).unwrap();
    set(&mut custom, "indicator_hide", Some("on")).unwrap();
    assert_eq!(
        keys(&custom),
        [NAME, BY, VALUE, TEST, THAN]
            .into_iter()
            .chain(look)
            .collect::<Vec<_>>(),
    );
    assert_eq!(custom.value, ["character", "level"]);
    assert_eq!((custom.test, custom.than.as_str()), (Test::More, "40"));
    assert_eq!(custom.look.hide_off, Some(true));
    assert!(
        custom.when.is_some(),
        "the condition kept, should it be wanted back"
    );

    assert!(set(&mut custom, BY, Some("sometimes")).is_err());
    assert!(set(&mut custom, TEST, Some("about")).is_err());
    assert!(set(&mut custom, WHEN, Some("stunned")).is_err());
    assert!(set(&mut custom, VALUE, Some("level")).is_err());
    assert!(set(&mut custom, "colour", Some("red")).is_err());

    let written = serde_json::to_string(&custom).unwrap();
    let read: CustomIndicator = serde_json::from_str(&written).unwrap();
    assert_eq!(read, custom, "read back as written");

    for key in [NAME, BY, WHEN, VALUE, TEST, THAN, "indicator_hide"] {
        set(&mut custom, key, None).unwrap();
    }
    assert_eq!(custom, CustomIndicator::default(), "all put back");
    assert_eq!(
        serde_json::to_string(&custom).unwrap(),
        r#"{"by":"when","test":"set"}"#
    );
}

/// A game value, as the Field widget says one, against each test.
#[test]
fn a_game_value_passes_its_test() {
    let cases = [
        (Test::Set, "", "Spirit Shield", true),
        (Test::Set, "", "—", false),
        (Test::Set, "", "", false),
        (Test::Set, "", "false", false),
        (Test::Set, "", "true", true),
        (Test::Set, "", "0", false),
        (Test::Set, "", "12", true),
        (Test::Set, "", "[]", false),
        (Test::Set, "", "Effects (0)", false),
        (Test::Set, "", "Effects (2)", true),
        (Test::Equals, "spirit shield", "Spirit Shield", true),
        (Test::Equals, "spirit", "Spirit Shield", false),
        (Test::Equals, "42", "42.0", true),
        (Test::More, "40", "42", true),
        (Test::More, "42", "42", false),
        (Test::More, "1", "Effects (3)", true),
        (Test::More, "40", "—", false),
        (Test::More, "forty", "42", false),
        (Test::Less, "50", "12", true),
        (Test::Less, "50", "NaN", false),
    ];
    for (test, than, value, holds) in cases {
        assert_eq!(passes(test, than, value), holds, "{value} {test:?} {than}");
    }
}

/// Custom indicators as drawn, each heard as lit, off or not known: lit by
/// a game indicator, lit by a custom status a trigger set, lit by a game
/// value that equals its words, off by one less than a number it is not,
/// and one with no rule yet.
#[test]
fn custom_indicators_as_drawn() {
    let by_indicator = |name: &str, id: &str| CustomIndicator {
        name: name.to_owned(),
        when: Some(Condition::Indicator {
            id: id.to_owned(),
            active: true,
        }),
        ..CustomIndicator::default()
    };
    let by_value = |name: &str, test, than: &str| CustomIndicator {
        name: name.to_owned(),
        by: By::Value,
        value: vec!["prepared".to_owned()],
        test,
        than: than.to_owned(),
        ..CustomIndicator::default()
    };
    let drawn = [
        Some(by_indicator("Stunned too", "stunned")),
        Some(by_indicator("Rooted", "rooted")),
        Some(by_value("Shield ready", Test::Equals, "spirit shield")),
        Some(by_value("Few", Test::Less, "3")),
        None,
    ];
    let mut state = crate::fixture::snapshot().state;
    state.status.set("stunned", true);
    state.prepared = Some("Spirit Shield".to_owned());
    let mut statuses = Flags::default();
    statuses.set("rooted", None);
    let flags = Flags::default();
    let mut harness = Harness::builder()
        .with_size((560.0, 40.0))
        .build_ui(move |ui| {
            ui.horizontal(|ui| {
                for (at, custom) in drawn.iter().enumerate() {
                    let name = custom
                        .as_ref()
                        .map_or(super::UNNAMED, CustomIndicator::name);
                    ui.allocate_ui(Vec2::new(104.0, crate::widget::LINE), |ui| {
                        draw(
                            ui,
                            custom.as_ref(),
                            (Some(&state), Some((&flags, &statuses))),
                            (name, None),
                            egui::Id::new(("custom", at)),
                        );
                    });
                }
            });
        });
    harness.run();
    for heard in [
        "Stunned too: yes",
        "Rooted: yes",
        "Shield ready: yes",
        "Few: no",
        "Custom indicator: not known",
    ] {
        assert!(harness.query_by_label(heard).is_some(), "{heard}");
    }
    crate::fixture::picture(&mut harness, "custom_indicators");
}
