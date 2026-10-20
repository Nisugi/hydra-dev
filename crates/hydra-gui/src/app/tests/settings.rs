//! The settings menu: opened from the hub on Hydra's own pages, and from a
//! play window on its character's, its keys and its widgets' pages; Hydra's
//! own changes made by the window and kept.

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
    harness
        .state_mut()
        .act(&context, HubAction::Menu(Choice::Settings(None)));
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

/// The settings menu open on Ashryn's `pages`, the page titled `shown`
/// clicked to.
pub(crate) fn opened_on(pages: Vec<Page>, shown: &str) -> Opened {
    let data = data(&format!("settings-{}", shown.to_lowercase()));
    let (mut app, seat, lines, runtime) = ashryn(&data);
    app.sessions.settings("GS3:Ashryn".to_owned(), pages);
    app.settings
        .open_at(Some(format!("{}:{}", seat.game, seat.name)), None);
    let mut harness = harness(app);
    harness.run();
    harness.run();
    // The contents list the page first; its own heading may read the same.
    if let Some(entry) = harness.get_all_by_label(shown).next() {
        entry.click();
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

/// A character's Macros page, which the binary lists as a table, is the
/// macro editor in the window.
#[test]
fn the_characters_macros_page_is_the_editor() {
    let macros = Page {
        id: "macros".to_owned(),
        title: "Macros".to_owned(),
        file: "layouts/prime_ashryn.macros.toml".to_owned(),
        takes: "at once".to_owned(),
        problem: None,
        rows: Vec::new(),
    };
    let opened = opened_on(vec![general(), macros], "Macros");
    assert!(
        opened.harness.query_by_label("+ New macro").is_some(),
        "the editor, not the table"
    );
    opened.tidy();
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

/// Settings lists every editor and tool, whoever's settings it shows:
/// Hotbars among the scope's own pages, the editors under Editors, and the
/// Tools; the Log opens for a character that plays, and not for Hydra's
/// own; the Survey opens its window, and Performance flips. (The Map is
/// not opened here: it would lay out the whole map.)
#[test]
fn every_editor_and_tool_is_in_the_side_list() {
    let data = data("settings-everything");
    let (app, seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .act(&context, HubAction::Menu(Choice::Settings(None)));
    harness.run();
    let entries = [
        "Hotbars",
        "Triggers",
        "Themes",
        "Cards",
        "Packs",
        "Web page",
        "Map ↗",
        "Survey ↗",
        "Log ↗",
        "Performance",
    ];
    // (Web page names a Window page switch as well)
    for entry in entries {
        assert!(
            harness.query_all_by_label(entry).next().is_some(),
            "{entry}, Hydra's own"
        );
    }
    harness.get_by_label("Log ↗").click();
    harness.run();
    assert!(
        harness.state().logs.is_empty(),
        "no character's Log to open"
    );

    harness.get_by_label("Performance").click();
    harness.run();
    assert!(harness.state().hub.perf, "switched on");
    harness.get_by_label("Survey ↗").click();
    harness.run();
    assert!(harness.state().surveyor.open);
    harness.state_mut().surveyor.open = false;
    harness.run();

    harness.state_mut().settings.open_at(
        Some(format!("{}:{}", seat.game, seat.name)),
        Some(KEYS_PAGE),
    );
    harness.run();
    for entry in entries {
        assert!(
            harness.query_all_by_label(entry).next().is_some(),
            "{entry}, Ashryn's"
        );
    }
    harness.get_by_label("Log ↗").click();
    // (its search field's cursor blinks: a few frames, not until still)
    harness.run_steps(3);
    assert!(harness.state().logs.contains_key(&seat.id), "Ashryn's Log");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// Click the play window's Menu, on its title bar: not the hub's, which is
/// beside *Shut down*.
fn click_play_menu(harness: &Harness<'_, App>) {
    let shut = harness.get_by_label("Shut down").rect().center().y;
    assert_eq!(
        harness.query_all_by_label("Menu").count(),
        2,
        "the hub's and the bar's"
    );
    harness
        .get_all_by_label("Menu")
        .find(|menu| (menu.rect().center().y - shut).abs() > 1.0)
        .expect("the play window's Menu")
        .click();
}

/// A play window's title bar has the hub's Menu: its Performance flips
/// the hub's switch, and Triggers opens Settings at the Triggers page on
/// the window's own character.
#[test]
fn a_play_windows_menu_opens_settings_on_its_character() {
    use crate::settings_menu::Outside;
    let data = data("settings-play-menu");
    let (app, seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);

    click_play_menu(&harness);
    harness.run();
    harness.get_by_label("Performance").click();
    harness.run();
    assert!(harness.state().hub.perf, "switched on");

    click_play_menu(&harness);
    harness.run();
    harness.get_by_label("Triggers").click();
    harness.run();
    let settings = &harness.state().settings;
    assert!(settings.open);
    assert_eq!(settings.outside(), Some(Outside::Triggers));
    let whose = format!("{}:{}", seat.game, seat.name);
    assert_eq!(settings.character(), Some(whose.as_str()), "its own");
    assert!(
        harness.query_by_label("New").is_some(),
        "the triggers' editor"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// The Keys page's id, which every scope has.
const KEYS_PAGE: &str = crate::settings_menu::KEYS;

/// The hub's entries open their editor as a page of Settings, drawn in it;
/// the theme editor's draft is worn only while its page shows; Packs and
/// the web page's address are pages too.
#[test]
fn an_editor_is_a_page_of_settings() {
    use crate::settings_menu::Outside;
    let data = data("settings-editors");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    let context = harness.ctx.clone();

    let page = |page| HubAction::Menu(Choice::Settings(Some(page)));
    harness.state_mut().act(&context, page(Outside::Triggers));
    harness.run();
    assert!(harness.state().settings.open);
    assert_eq!(harness.state().settings.outside(), Some(Outside::Triggers));
    assert!(
        harness.query_by_label("New").is_some(),
        "the triggers' editor"
    );

    harness.state_mut().act(&context, page(Outside::Themes));
    harness.run();
    assert!(harness.state().themer.open, "its draft begun");
    assert!(harness.query_by_label("Wear while editing").is_some());
    harness.get_by_label("Triggers").click();
    harness.run();
    assert!(!harness.state().themer.open, "left: no draft worn");

    harness.state_mut().act(&context, page(Outside::Cards));
    harness.run();
    assert!(
        harness.query_by_label("Add to the card").is_some(),
        "the cards' editor"
    );

    harness.state_mut().settings.open_page(Outside::Packs);
    harness.run();
    assert!(harness.query_by_label("Look for packs").is_some());
    harness.state_mut().settings.open_page(Outside::Web);
    harness.run();
    assert!(
        harness
            .query_by_label_contains("The web page is not served")
            .is_some()
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// A page taller than Settings scrolls: eighty packs installed, the Packs
/// page's last row starts below the window and a turn of the wheel over
/// the page brings it up.
#[test]
fn a_tall_editor_page_scrolls() {
    use crate::settings_menu::Outside;
    let data = data("settings-packs-scroll");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let ledger = gs_base::packs::ledger_path(&data);
    std::fs::create_dir_all(ledger.parent().expect("a folder")).expect("made");
    let mut listed = String::new();
    for n in 0..80 {
        let _ = std::fmt::Write::write_fmt(
            &mut listed,
            format_args!("[pack.doll_{n:03}]\nversion = \"1\"\nkind = \"dolls\"\n"),
        );
    }
    std::fs::write(&ledger, listed).expect("written");
    let mut harness = harness(app);
    harness.state_mut().settings.open_page(Outside::Packs);
    harness.run();
    let before = harness.get_by_label("Doll 079").rect();
    assert!(before.min.y > 900.0, "below the window: {before:?}");
    let over = harness.get_by_label("Look for packs").rect().center() + egui::vec2(0.0, 120.0);
    harness.hover_at(over);
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -4000.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(60);
    let after = harness.get_by_label("Doll 079").rect();
    assert!(after.max.y < 900.0, "scrolled into the window: {after:?}");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// The Hotbars page works through the character Settings shows: its own
/// bars and everyone's, kept for it alone or for everyone; with Hydra's own
/// shown, everyone's alone. `.hotbars` opens it at the character's.
#[test]
fn the_hotbars_page_is_the_shown_characters() {
    use crate::settings_menu::Outside;
    let data = data("settings-hotbars");
    let (app, seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    harness
        .state_mut()
        .settings
        .open_at(None, Some(Outside::Hotbars.id()));
    harness.run();
    // A bar begun shows where it may be kept.
    harness.get_by_label("+ New bar").click();
    harness.run();
    assert!(harness.query_by_label("every character").is_some());
    assert!(
        harness.query_by_label("Ashryn only").is_none(),
        "Hydra's own"
    );

    let said = harness.state_mut().hotbars_command(&seat, "");
    assert!(said[0].contains("hotbars"), "{said:?}");
    harness.run();
    assert_eq!(harness.state().settings.character(), Some("GS3:Ashryn"));
    assert_eq!(harness.state().settings.outside(), Some(Outside::Hotbars));
    harness.get_by_label("+ New bar").click();
    harness.run();
    assert!(
        harness.query_by_label("Ashryn only").is_some(),
        "Ashryn's own"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// A page clicked to from Hotbars is drawn in the frame of the click, with
/// nothing of the hotbar editor's character held: the card editor, whose
/// A character that is not playing has its hotbars and its macros edited
/// all the same, from its files: a bar begun may be kept for it, and a
/// macro saved lands in its own macros file.
#[test]
fn a_character_not_playing_has_its_hotbars_and_macros_edited() {
    use crate::settings_menu::Outside;
    let data = data("settings-offline");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    harness
        .state_mut()
        .settings
        .open_at(Some("GS3:Baelor".to_owned()), Some(Outside::Hotbars.id()));
    harness.run();
    harness.run();
    harness.get_by_label("+ New bar").click();
    harness.run();
    assert!(
        harness.query_by_label("Baelor only").is_some(),
        "Baelor's own, though Baelor is not playing"
    );
    harness
        .state_mut()
        .settings
        .open_at(Some("GS3:Baelor".to_owned()), Some(Outside::Macros.id()));
    harness.run();
    harness.run();
    harness.get_by_label("+ New macro").click();
    harness.run();
    let made = hydra_ui::macros::MacroDef {
        name: "look".to_owned(),
        chain: "look".to_owned(),
        ..hydra_ui::macros::MacroDef::default()
    };
    let edited = harness.state().edited();
    assert_eq!(
        (edited.name.as_str(), edited.session, edited.own),
        ("Baelor", None, true)
    );
    harness.state_mut().macro_asked(
        Some(&edited),
        crate::macro_editor::Asked::Save {
            made: Box::new(made),
            own: true,
            was: None,
        },
    );
    let (file, problems) = hydra_board::macros_for(&data, Some("Prime"), "Baelor");
    assert!(problems.is_empty(), "{problems:?}");
    assert!(file.named("look").is_some(), "saved to Baelor's own file");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// widgets read the same character's story, opens.
#[test]
fn the_cards_page_opens_from_the_hotbars_page() {
    use crate::settings_menu::Outside;
    let data = data("settings-hotbars-cards");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    harness
        .state_mut()
        .settings
        .open_at(None, Some(Outside::Hotbars.id()));
    harness.run();
    assert!(harness.query_by_label("+ New bar").is_some(), "on Hotbars");

    harness.get_by_label("Cards").click();
    harness.run();
    assert_eq!(harness.state().settings.outside(), Some(Outside::Cards));
    assert!(
        harness.query_by_label("Add to the card").is_some(),
        "the cards' editor"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}
