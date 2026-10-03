//! The settings menu: opened from the hub on Hydra's own pages, and from a
//! play window on its character's, its keys and its widgets' pages; Hydra's
//! own changes made by the window and kept.

use hydra_ui::settings::{Page, Row, RowKind, Value};

use super::*;
use crate::settings_menu::MenuAsked;

/// A character's *General* page, as the binary would give it.
fn general() -> Page {
    Page {
        id: "general".to_owned(),
        title: "General".to_owned(),
        file: "prime_ashryn.settings.json".to_owned(),
        takes: "at once".to_owned(),
        problem: None,
        rows: vec![Row {
            key: "symbol".to_owned(),
            label: "Command symbol".to_owned(),
            help: String::new(),
            kind: RowKind::Text,
            value: Value::Text(".".to_owned()),
            here: false,
            from: None,
        }],
    }
}

/// The hub's Settings opens Hydra's own pages: *Window*, with the two
/// switches that left the hub, and *Keys*.
#[test]
fn the_hubs_settings_opens_hydras_own_pages() {
    let data = data("settings-own");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    assert!(harness.query_by_label("Record").is_none(), "off the hub");
    assert_eq!(
        harness.query_all_by_label("Settings").count(),
        2,
        "the hub's, and the play window's"
    );
    let context = harness.ctx.clone();
    harness.state_mut().act(&context, HubAction::Settings);
    harness.run();
    assert!(harness.state().settings.open);
    assert_eq!(harness.state().settings.character(), None, "Hydra's own");
    assert!(harness.query_all_by_label("Record sessions").count() > 0);
    assert!(harness.query_all_by_label("Player log").count() > 0);
    assert_eq!(
        harness.query_all_by_label("Keys").count(),
        2,
        "the page, and the play window's menu"
    );
    let _ = std::fs::remove_dir_all(&data);
}

/// A change on the *Window* page is the window's own, kept in its file.
#[test]
fn a_window_page_change_is_kept() {
    let data = data("settings-window");
    let (mut app, _seat, _lines, _runtime) = ashryn(&data);
    app.settings.open_at(None, None);
    app.menu_asked(MenuAsked::Own {
        key: "player_log".to_owned(),
        to: Some("off".to_owned()),
    });
    assert!(!crate::own::keeps_player_log(&data));
    app.menu_asked(MenuAsked::Own {
        key: "player_log".to_owned(),
        to: None,
    });
    assert!(crate::own::keeps_player_log(&data), "back to its default");
    let _ = std::fs::remove_dir_all(&data);
}

/// A play window's Settings opens its character's pages: the binary's, its
/// keys, and the widgets' own pages of its window.
#[test]
fn a_characters_pages_are_the_binarys_its_keys_and_its_widgets() {
    let data = data("settings-character");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    app.sessions
        .settings("GS3:Ashryn".to_owned(), vec![general()]);
    app.settings
        .open_at(Some(format!("{}:{}", seat.game, seat.name)), None);
    let mut harness = harness(app);
    harness.run();
    assert!(
        harness.query_by_label("Command symbol").is_some(),
        "its first page"
    );
    assert_eq!(harness.query_all_by_label("Keys").count(), 2);
    assert!(
        harness.query_by_label("Health (Vitals)").is_some(),
        "a widget's page, its window being open"
    );
    let _ = std::fs::remove_dir_all(&data);
}

/// Every character's keys cannot take a change meant for one character's.
#[test]
fn a_characters_own_key_change_needs_a_character() {
    let data = data("settings-keys");
    let (mut app, _seat, _lines, _runtime) = ashryn(&data);
    assert!(
        app.key_change_for(None, &crate::keys::page::KeyChange::Choose(2))
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&data);
}
