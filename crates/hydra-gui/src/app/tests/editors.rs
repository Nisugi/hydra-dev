//! The Editors window: every editor a page of it, opened from the hub's
//! Menu, from a play window's working for its character, and by the
//! commands that name an editor; the editors kept for a character working
//! for the one its picker names.

use egui_kittest::Harness;

use super::*;
use crate::editors_menu::Editor;
use crate::main_menu::Choice;

/// The hub's Menu opens an editor in the Editors window, drawn in it; the
/// theme editor's draft is worn only while its page shows; every editor is
/// along the window's top, and Settings lists none.
#[test]
fn an_editor_is_a_page_of_the_editors_window() {
    let data = data("editors-pages");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    let context = harness.ctx.clone();
    let editor = |editor| HubAction::Menu(Choice::Editor(editor));

    harness.state_mut().act(&context, editor(Editor::Triggers));
    harness.run();
    assert!(harness.state().editors.open);
    assert!(!harness.state().settings.open, "not Settings");
    assert_eq!(harness.state().editors.showing(), Some(Editor::Triggers));
    assert!(
        harness.query_by_label("New").is_some(),
        "the triggers' editor"
    );
    for listed in Editor::ALL {
        assert!(
            harness.query_by_label(listed.title()).is_some(),
            "{listed:?} down the side"
        );
    }

    harness.state_mut().act(&context, editor(Editor::Themes));
    harness.run();
    assert!(harness.state().themer.open, "its draft begun");
    assert!(harness.query_by_label("Wear while editing").is_some());
    harness.get_by_label("Triggers").click();
    harness.run();
    assert!(!harness.state().themer.open, "left: no draft worn");

    harness.state_mut().act(&context, editor(Editor::Cards));
    harness.run();
    assert!(
        harness.query_by_label("Add to the card").is_some(),
        "the cards' editor"
    );
    harness.state_mut().editors.open(Editor::Packs);
    harness.run();
    assert!(harness.query_by_label("Look for packs").is_some());
    harness.state_mut().editors.open(Editor::Icons);
    harness.run();
    assert!(
        harness.query_by_label("Copy one in").is_some(),
        "the Icons page"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// A page taller than the window scrolls: eighty dolls installed, every
/// group of them opened, the Packs page's last row starts below the window
/// and a turn of the wheel over the page brings it up.
#[test]
fn a_tall_editor_page_scrolls() {
    let data = data("editors-packs-scroll");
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
    harness.state_mut().editors.open(Editor::Packs);
    harness.run();
    harness.get_by_label("Dolls (80)").click();
    harness.run();
    // (the last group first, so each one above stays where it was)
    for at in (0..8).rev() {
        let group = format!("Sets {}–{}", at * 10 + 1, at * 10 + 10);
        harness.get_by_label(&group).click();
        harness.run();
    }
    let before = harness.get_by_label("079").rect();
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
    let after = harness.get_by_label("079").rect();
    assert!(after.max.y < 900.0, "scrolled into the window: {after:?}");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// The Hotbars page works for the character the window's picker names:
/// its own bars and everyone's, kept for it alone or for everyone; working
/// for every character, everyone's alone. `.hotbars` opens it working for
/// the character.
#[test]
fn the_hotbars_page_works_for_the_windows_character() {
    let data = data("editors-hotbars");
    let (app, seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    harness.state_mut().editors.open_at(None, Editor::Hotbars);
    harness.run();
    assert!(harness.query_by_label("For").is_some(), "the picker");
    assert_eq!(harness.state().editors.character(), None, "every character");
    // A bar begun shows where it may be kept.
    harness.get_by_label("+ New bar").click();
    harness.run();
    assert!(harness.query_by_label("every character").is_some());
    assert!(
        harness.query_by_label("Ashryn only").is_none(),
        "every character's"
    );

    let said = harness.state_mut().hotbars_command(&seat, "");
    assert!(said[0].contains("hotbars"), "{said:?}");
    harness.run();
    assert_eq!(harness.state().editors.character(), Some("GS3:Ashryn"));
    assert_eq!(harness.state().editors.showing(), Some(Editor::Hotbars));
    harness.get_by_label("+ New bar").click();
    harness.run();
    assert!(
        harness.query_by_label("Ashryn only").is_some(),
        "Ashryn's own"
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// A character that is not playing has its hotbars and its macros edited
/// all the same, from its files: a bar begun may be kept for it, and a
/// macro saved lands in its own macros file.
#[test]
fn a_character_not_playing_has_its_hotbars_and_macros_edited() {
    let data = data("editors-offline");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    harness
        .state_mut()
        .editors
        .open_at(Some("GS3:Baelor".to_owned()), Editor::Hotbars);
    harness.run();
    harness.run();
    harness.get_by_label("+ New bar").click();
    harness.run();
    assert!(
        harness.query_by_label("Baelor only").is_some(),
        "Baelor's own, though Baelor is not playing"
    );
    harness.state_mut().editors.open(Editor::Macros);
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

/// A page clicked to from Hotbars is drawn in the frame of the click, with
/// nothing of the hotbar editor's character held: the card editor, whose
/// widgets read the same character's story, opens.
#[test]
fn the_cards_page_opens_from_the_hotbars_page() {
    let data = data("editors-hotbars-cards");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    harness.state_mut().editors.open_at(None, Editor::Hotbars);
    harness.run();
    assert!(harness.query_by_label("+ New bar").is_some(), "on Hotbars");

    harness.get_by_label("Cards").click();
    harness.run();
    assert_eq!(harness.state().editors.showing(), Some(Editor::Cards));
    assert!(
        harness.query_by_label("Add to the card").is_some(),
        "the cards' editor"
    );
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

/// A play window's title bar has the Menu: its Editors list opens the
/// Editors window at the Triggers page, working for the window's own
/// character; Logs opens its character's Log. Performance is the hub's
/// alone.
#[test]
fn a_play_windows_menu_opens_an_editor_for_its_character() {
    let data = data("editors-play-menu");
    let (app, seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);

    click_play_menu(&harness);
    harness.run();
    assert!(
        harness.query_by_label("Performance").is_none(),
        "the hub's alone"
    );
    harness.get_by_label_contains("Editors").click();
    harness.run();
    harness.get_by_label("Triggers").click();
    harness.run();
    let editors = &harness.state().editors;
    assert_eq!(editors.showing(), Some(Editor::Triggers));
    let whose = format!("{}:{}", seat.game, seat.name);
    assert_eq!(editors.character(), Some(whose.as_str()), "its own");
    assert!(
        harness.query_by_label("New").is_some(),
        "the triggers' editor"
    );
    // Shut, so the play window's Menu is not under it.
    harness.state_mut().editors.open = false;
    harness.run();

    click_play_menu(&harness);
    harness.run();
    harness.get_by_label("Logs").click();
    // (its search field's cursor blinks: a few frames, not until still)
    harness.run_steps(3);
    assert!(harness.state().logs.contains_key(&seat.id), "Ashryn's Log");
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// The play window's Keys menu opens the Keybinds page, working for the
/// window's character.
#[test]
fn the_keys_menu_opens_the_keybinds_page() {
    let data = data("editors-keys-menu");
    let (mut app, seat, _lines, _runtime) = ashryn(&data);
    app.asked(
        &egui::Context::default(),
        &[Arc::clone(&seat)],
        &seat,
        crate::play::Asked::Menu(Choice::Editor(Editor::Keybinds)),
    );
    assert_eq!(app.editors.showing(), Some(Editor::Keybinds));
    assert_eq!(app.editors.character(), Some("GS3:Ashryn"));
    let _ = std::fs::remove_dir_all(&data);
}

/// The Keybinds page reads the keybinds files again on a click, and says
/// so: the Keys menu's, which a new bar does not show.
#[test]
fn the_keybinds_page_reads_the_keys_again() {
    let data = data("editors-keys-reload");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    harness.state_mut().editors.open(Editor::Keybinds);
    harness.run();
    harness.get_by_label("Read the keybinds again").click();
    harness.run();
    assert!(
        harness
            .query_by_label("The keybinds files are read again.")
            .is_some()
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}

/// A rule made from a line opens the Editors window at the Streams page,
/// new in the form and tried on its line; saved, it is first among the
/// rules every session sorts by at once, and the file has it.
#[test]
fn a_rule_brought_from_a_line_is_saved_on_the_streams_page() {
    let data = data("editors-streams");
    let (app, _seat, _lines, _runtime) = ashryn(&data);
    let mut harness = harness(app);
    let runs = [hydra_ui::StyledRun::plain("A warg howls.")];
    let brought = crate::stream_editor::Brought::of(Some("main"), &runs, "ambients");
    harness.state_mut().bring_rule(brought.clone());
    harness.run();
    assert_eq!(harness.state().editors.showing(), Some(Editor::Streams));
    assert!(
        harness
            .query_by_label("Its words find this line.")
            .is_some()
    );
    harness.get_by_label("Save").click();
    harness.run();
    let rules = harness.state().sessions.stream_rules().current();
    assert_eq!(
        rules.rules().rules.first(),
        Some(&brought.rule),
        "tried first"
    );
    assert_eq!(rules.streams(), ["ambients", "combat", "loot"]);
    crate::store::flush();
    let written = hydra_session::stream_rules::Rules::load(&data).expect("written");
    assert_eq!(
        written.rules,
        [
            brought.rule,
            hydra_session::stream_rules::Rule::fighting(),
            hydra_session::stream_rules::Rule::looting()
        ]
    );
    drop(harness);
    let _ = std::fs::remove_dir_all(&data);
}
