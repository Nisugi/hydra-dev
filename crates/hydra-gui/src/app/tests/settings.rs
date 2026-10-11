//! The settings menu: opened from the hub on Hydra's own pages, and from a
//! play window on its character's, its keys and its widgets' pages; Hydra's
//! own changes made by the window and kept.

use std::path::PathBuf;
use std::sync::Arc;

use egui_kittest::Harness;
use hydra_ui::settings::{Page, Row, RowKind, Value};
use tokio::sync::mpsc;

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
        1,
        "the play window's; the hub's is in its closed Menu"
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

/// The windows drawn with the settings menu open on Ashryn's pages, and
/// what keeps them alive: the seat, its lines and the runtime.
pub(crate) struct Opened {
    pub(crate) harness: Harness<'static, App>,
    data: PathBuf,
    _seat: Arc<Seat>,
    _lines: mpsc::UnboundedReceiver<String>,
    _runtime: tokio::runtime::Runtime,
}

impl Opened {
    /// The data folder taken away.
    pub(crate) fn tidy(self) {
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

/// The settings menu opened from Ashryn's play window: its character's
/// pages, with the Vitals window's page unfolded.
pub(crate) fn opened_on_ashryns_pages() -> Opened {
    let data = data("settings-character");
    let (mut app, seat, lines, runtime) = ashryn(&data);
    app.sessions
        .settings("GS3:Ashryn".to_owned(), vec![general()]);
    app.settings
        .open_at(Some(format!("{}:{}", seat.game, seat.name)), None);
    let mut harness = harness(app);
    harness.run();
    harness.run();
    // A widget's page, its window being open: under its window's name,
    // folded until the name is clicked. The play window names its Vitals
    // window too: the menu's heading is the one that folds, so every one
    // is clicked.
    for heading in harness.get_all_by_label("Vitals") {
        heading.click();
    }
    harness.run();
    Opened {
        harness,
        data,
        _seat: seat,
        _lines: lines,
        _runtime: runtime,
    }
}

/// A play window's Settings opens its character's pages: the binary's, its
/// keys, and the widgets' own pages of its window.
#[test]
fn a_characters_pages_are_the_binarys_its_keys_and_its_widgets() {
    let data = data("settings-character-pages");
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
    // A widget's page, its window being open: under its window's name,
    // folded until the name is clicked.
    assert!(harness.query_by_label("Health").is_none(), "folded");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);

    let mut opened = opened_on_ashryns_pages();
    crate::fixture::picture(&mut opened.harness, "settings_menu");
    assert!(
        opened.harness.query_by_label("Health").is_some(),
        "a widget's page, under its window"
    );
    opened.tidy();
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

/// Despana is worn unless chosen; a theme chosen on the Window page is worn
/// at the next frame, a file in the themes folder among them; one that
/// cannot be worn is said, and Despana worn.
#[test]
fn the_theme_chosen_is_worn() {
    use hydra_ui::theme::{Theme, Themes, Token};
    let data = data("settings-theme");
    std::fs::create_dir_all(data.join("themes")).expect("made");
    std::fs::write(
        data.join("themes").join("ember.toml"),
        "base = \"Despana\"\n[pins]\naccent = \"#c9733a\"\n",
    )
    .expect("written");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    let despana = Themes::built_in().outfit(Theme::DEFAULT).expect("built in");
    assert_eq!(crate::theme::palette(&harness.ctx), despana.palette);

    let said = harness.state_mut().own.change("theme", Some("ember"));
    assert!(said.is_ok(), "{said:?}");
    harness.state_mut().worn = None;
    harness.run();
    assert_eq!(
        crate::theme::palette(&harness.ctx).get(Token::Accent),
        [0xc9, 0x73, 0x3a]
    );

    let _ = harness.state_mut().own.change("theme", Some("Nope"));
    harness.state_mut().worn = None;
    harness.run();
    assert_eq!(crate::theme::palette(&harness.ctx), despana.palette);
    assert!(harness.state().theme_problem.is_some());
    let _ = std::fs::remove_dir_all(&data);
}

/// The Title bar page: each side a row of pickers, one an item and one to
/// add; a pick changes the side at once.
#[test]
fn the_title_bar_page_is_rows_of_pickers() {
    let data = data("settings-titlebar");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    app.sessions
        .settings("GS3:Ashryn".to_owned(), vec![general()]);
    app.settings.open_at(
        Some(format!("{}:{}", seat.game, seat.name)),
        Some(crate::play::titlebar::PAGE),
    );
    let mut harness = harness(app);
    harness.run();
    harness.run();
    // Each side's heading, and its row of pickers under it.
    for side in ["Left", "Centre", "Right"] {
        assert!(harness.query_by_label(side).is_some(), "{side}");
    }
    let _ = std::fs::remove_dir_all(&data);
}
