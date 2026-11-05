//! The settings menu: opened from the hub on Hydra's own pages, and from a
//! play window on its character's and its widgets' pages; Hydra's own
//! changes made by the window and kept. The editors are the Editors
//! window's (`editors.rs`).

use std::path::PathBuf;
use std::sync::Arc;

use egui_kittest::Harness;
use hydra_ui::settings::{Page, Row, RowKind, Value};
use tokio::sync::mpsc;

use super::*;
use crate::main_menu::Choice;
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
            needs: None,
        }],
    }
}

/// The hub's Settings opens Hydra's own pages: *General*, with the two
/// switches that left the hub; the keys are the Editors window's.
#[test]
fn the_hubs_settings_opens_hydras_own_pages() {
    let data = data("settings-own");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    assert!(harness.query_by_label("Record").is_none(), "off the hub");
    assert!(
        harness.query_by_label("Settings").is_none(),
        "in the hub's and the play window's closed Menus alone"
    );
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .act(&context, HubAction::Menu(Choice::Settings));
    harness.run();
    assert!(harness.state().settings.open);
    assert_eq!(harness.state().settings.character(), None, "Hydra's own");
    assert!(harness.query_all_by_label("Web page").count() > 0);
    // The logs are each character's, on its own Logs page.
    assert_eq!(harness.query_all_by_label("Record sessions").count(), 0);
    assert_eq!(harness.query_all_by_label("Player log").count(), 0);
    assert!(
        harness.query_by_label("Keys").is_none(),
        "the keys are the Editors window's, and off a new bar"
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
/// pages, with *Widgets* unfolded down to the Vitals window's pages.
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
    // A widget's page, its window being open: under *Widgets*, its
    // category and its window's name, each folded until it is clicked. The
    // play window names its Vitals window too: the menu's heading is the
    // one that folds, so every one is clicked.
    for heading in ["Widgets", "Progress bars"] {
        harness.get_by_label(heading).click();
        harness.run();
    }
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

/// A character's Macros page, which the binary lists as a table, is not
/// one of Settings': the macro editor is the Editors window's.
#[test]
fn the_characters_macros_page_is_the_editors() {
    let data = data("settings-macros");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    let macros = Page {
        id: "macros".to_owned(),
        title: "Macros".to_owned(),
        file: "layouts/prime_ashryn.macros.toml".to_owned(),
        takes: "at once".to_owned(),
        problem: None,
        rows: Vec::new(),
    };
    app.sessions
        .settings("GS3:Ashryn".to_owned(), vec![general(), macros]);
    app.settings
        .open_at(Some(format!("{}:{}", seat.game, seat.name)), None);
    let mut harness = harness(app);
    harness.run();
    harness.run();
    assert!(
        harness.query_by_label("Command symbol").is_some(),
        "its page"
    );
    assert!(harness.query_by_label("Macros").is_none(), "not listed");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// A play window's Settings opens its character's pages: the binary's and
/// the widgets' own pages of its window.
#[test]
fn a_characters_pages_are_the_binarys_and_its_widgets() {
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
    assert!(
        harness.query_by_label("Keys").is_none(),
        "the keys are the Editors window's, and off a new bar"
    );
    // A widget's page, its window being open: under *Widgets*, its
    // category and its window's name, folded until each is clicked.
    assert!(harness.query_by_label("Health").is_none(), "folded");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);

    let mut opened = opened_on_ashryns_pages();
    crate::fixture::picture(&mut opened.harness, "settings_menu");
    // Hydra's own over the character's, and the window's own among its.
    // (Drawers names the play window's title bar button too)
    for page in ["Hub", "Drawers", "Window"] {
        assert!(
            opened.harness.query_all_by_label(page).next().is_some(),
            "{page}"
        );
    }
    assert!(
        opened.harness.query_by_label("Health").is_some(),
        "a widget's page, under its window"
    );
    assert!(
        opened.harness.query_all_by_label("Window").count() >= 2,
        "the Vitals window's own page, beside the character's Window"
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

    let said = harness
        .state_mut()
        .sessions
        .own()
        .change("theme", Some("ember"));
    assert!(said.is_ok(), "{said:?}");
    harness.state_mut().worn = None;
    harness.run();
    assert_eq!(
        crate::theme::palette(&harness.ctx).get(Token::Accent),
        [0xc9, 0x73, 0x3a]
    );

    let _ = harness
        .state_mut()
        .sessions
        .own()
        .change("theme", Some("Nope"));
    harness.state_mut().worn = None;
    harness.run();
    assert_eq!(crate::theme::palette(&harness.ctx), despana.palette);
    assert!(harness.state().theme_problem.is_some());
    let _ = std::fs::remove_dir_all(&data);
}

/// A character's *Theme* page, as the binary would give it, naming `theme`
/// (empty for Hydra's).
fn theme_page(theme: &str) -> Page {
    Page {
        id: "theme".to_owned(),
        title: "Theme".to_owned(),
        file: "prime_ashryn.settings.json".to_owned(),
        takes: "at once".to_owned(),
        problem: None,
        rows: vec![Row {
            key: "theme".to_owned(),
            label: "Theme".to_owned(),
            help: String::new(),
            kind: RowKind::Choice(vec![
                (String::new(), "Hydra's".to_owned()),
                ("ember".to_owned(), "ember".to_owned()),
            ]),
            value: Value::Text(theme.to_owned()),
            here: !theme.is_empty(),
            from: None,
            needs: None,
        }],
    }
}

/// *Edit this theme...* on a character's *Theme* page opens the Editors
/// window at the theme editor, its draft the theme the page names; with
/// none named, Hydra's.
#[test]
fn edit_this_theme_opens_the_editor_on_it() {
    let data = data("settings-edit-theme");
    std::fs::create_dir_all(data.join("themes")).expect("made");
    std::fs::write(
        data.join("themes").join("ember.toml"),
        "base = \"Despana\"\n[pins]\naccent = \"#c9733a\"\n",
    )
    .expect("written");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    app.sessions.settings(
        "GS3:Ashryn".to_owned(),
        vec![general(), theme_page("ember")],
    );
    app.settings
        .open_at(Some(format!("{}:{}", seat.game, seat.name)), Some("theme"));
    let mut harness = harness(app);
    harness.run();
    harness.run();
    harness.get_by_label("Edit this theme...").click();
    harness.run();
    let app = harness.state();
    assert_eq!(
        app.editors.showing(),
        Some(crate::editors_menu::Editor::Themes)
    );
    assert!(app.themer.open);
    assert_eq!(app.themer.draft(&app.themes).name, "ember", "the page's");

    harness
        .state_mut()
        .menu_asked(MenuAsked::EditTheme(String::new()));
    let app = harness.state();
    assert_eq!(
        app.themer.draft(&app.themes).name,
        "My Despana",
        "Hydra's, a built-in, starts a theme of its own"
    );
    drop(harness);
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

/// Settings lists no tool and no editor, whoever's settings it shows: the
/// Menu holds them.
#[test]
fn no_tool_and_no_editor_is_in_the_side_list() {
    let data = data("settings-everything");
    let (app, seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .act(&context, HubAction::Menu(Choice::Settings));
    harness.run();
    let elsewhere = [
        "Map ↗",
        "Survey ↗",
        "Log ↗",
        "Reports ↗",
        "Performance",
        "Triggers",
        "Themes",
        "Cards",
        "Packs",
        "Icons",
        "Controller",
    ];
    for name in elsewhere {
        assert!(
            harness.query_by_label(name).is_none(),
            "{name}, Hydra's own"
        );
    }
    // At Hydra's own page, not waiting for the binary's pages.
    harness.state_mut().settings.open_at(
        Some(format!("{}:{}", seat.game, seat.name)),
        Some(hydra_board::own::PAGE),
    );
    harness.run();
    for name in elsewhere {
        assert!(harness.query_by_label(name).is_none(), "{name}, Ashryn's");
    }
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// The Menu's Pair opens the Pair window, not a page of Settings: the web
/// page not served, it says so and offers to serve it; Close shuts it.
#[test]
fn pair_opens_its_own_window() {
    let data = data("settings-pair");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .act(&context, HubAction::Menu(Choice::Pair));
    harness.run();
    assert!(harness.state().pairing.open);
    assert!(!harness.state().settings.open, "not Settings");
    assert!(harness.query_by_label("Pair a phone or tablet").is_some());
    assert!(harness.query_by_label("Serve it").is_some(), "not served");
    harness.get_by_label("Close").click();
    harness.run();
    assert!(!harness.state().pairing.open, "shut");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}
