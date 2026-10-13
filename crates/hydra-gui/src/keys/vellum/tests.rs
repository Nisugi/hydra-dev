use super::*;

/// Vellum's keybinds file as it ships, every key at its default.
const SHIPPED: &str = include_str!("../../../tests/fixtures/vellum_keybinds.toml");

/// What `key`, as Hydra writes it, does among `keys`.
fn find<'a>(keys: &'a [Imported], key: &str) -> Option<&'a Macro> {
    let chord = Chord::parse(key).ok()?;
    keys.iter()
        .find(|imported| imported.chord == chord)
        .map(|imported| &imported.does)
}

/// Whether a line said holds `words`.
fn said(read: &Read, words: &str) -> bool {
    read.said.iter().any(|line| line.contains(words))
}

/// Vellum's file as it ships is Vellum's own: nothing comes over, nothing
/// is said, and every key of `[user]` and `[app]` is counted as its
/// default.
#[test]
fn vellums_shipped_keys_bring_nothing() {
    let read = read(SHIPPED).expect("read");
    assert!(read.keys.is_empty(), "{:?}", read.keys);
    assert!(read.said.is_empty(), "{:?}", read.said);
    assert_eq!(read.defaults, 51 + 5, "[user]'s and [app]'s");
}

/// A player's own keys come over, made Hydra's: macros sent as Vellum
/// sends them, its actions as Hydra's, Find's from `[app]`; what Hydra
/// cannot bind is said, each by its key; keys at Vellum's default are left.
#[test]
fn a_players_own_keys_come_over() {
    let file = r#"
[app]
start_search = "ctrl+g"
quit = "ctrl+q"

[menu]
save = "ctrl+w"
cancel = "esc"

[user]
up = "previous_command"
tab = "switch_current_window"
f5 = { macro_text = "stance offensive\rattack\r" }
"alt+f5" = { macro_text = "prep 901\rs1.5\rcast" }
"ctrl+alt+num_+" = { macro_text = "look\r" }
"ctrl+[" = "target_previous"
"Ctrl+]" = "target_next"
"shift+page_up" = "scroll_current_window_up_one"
"ctrl+alt+r" = "send_second_last_command"
f9 = "tts_next"
"ctrl+e" = "cursor_end"
f2 = { macro_text = "kill <target_id>\r" }
q = { macro_text = "quit\r" }
"ctrl+!" = "send_last_command"
"#;
    let read = read(file).expect("read");
    let send = |text: &str| Some(Macro::Send(text.to_owned()));
    let act = |action| Some(Macro::Act(action));
    assert_eq!(
        find(&read.keys, "F5").cloned(),
        send("stance offensive\rattack")
    );
    assert_eq!(
        find(&read.keys, "Alt+F5").cloned(),
        send("prep 901\rs1.5\rcast"),
        "sent with no last \\r too, its wait kept"
    );
    assert_eq!(
        find(&read.keys, "Ctrl+Alt+NumpadAdd").cloned(),
        send("look"),
        "an old spelling of the numpad's +"
    );
    assert_eq!(
        find(&read.keys, "Ctrl+BracketLeft").cloned(),
        act(Action::TargetPrevious)
    );
    assert_eq!(
        find(&read.keys, "Ctrl+BracketRight").cloned(),
        act(Action::TargetNext),
        "a key's case is Vellum's to ignore"
    );
    assert_eq!(
        find(&read.keys, "Shift+PageUp").cloned(),
        act(Action::ScrollLineUp)
    );
    assert_eq!(
        find(&read.keys, "Ctrl+Alt+KeyR").cloned(),
        act(Action::RepeatSecondLast)
    );
    assert_eq!(
        find(&read.keys, "Ctrl+KeyG").cloned(),
        act(Action::Find),
        "[app]'s"
    );
    assert_eq!(read.keys.len(), 8, "{:?}", read.keys);
    assert_eq!(read.defaults, 2, "up and tab, as Vellum ships them");
    assert!(said(&read, "f9: Hydra has no key action for tts_next"));
    assert!(said(
        &read,
        "ctrl+e: cursor_end: Hydra's command line does this itself"
    ));
    assert!(said(&read, "f2: Hydra has no <target_id>"));
    assert!(said(&read, "q: KeyQ types"));
    assert!(said(
        &read,
        "ctrl+!: Hydra names a key, not the mark it types"
    ));
    assert!(said(&read, "ctrl+q ([app] quit)"));
    assert!(said(&read, "[menu] save:"), "{:?}", read.said);
    assert_eq!(read.said.len(), 7, "{:?}", read.said);
}

/// A named set holds its keys at the top of its file; a macro written in a
/// TOML string that keeps `\r` as written breaks its commands all the same.
#[test]
fn a_named_set_is_read_from_the_top_of_its_file() {
    let file = r#"
f5 = { macro_text = "hide\r" }
f4 = { macro_text = 'stand\rlook' }
"ctrl+r" = "send_last_command"
"#;
    let read = read(file).expect("read");
    assert_eq!(
        find(&read.keys, "F5"),
        Some(&Macro::Send("hide".to_owned()))
    );
    assert_eq!(
        find(&read.keys, "F4"),
        Some(&Macro::Send("stand\rlook".to_owned()))
    );
    assert_eq!(read.keys.len(), 2);
    assert_eq!(read.defaults, 1, "ctrl+r, as Vellum ships it");
}

/// A file that is not TOML is not one of Vellum's.
#[test]
fn a_file_not_toml_is_refused() {
    let refused = read("<settings><macros/></settings>").expect_err("not TOML");
    assert!(
        refused.starts_with("not a Vellum keybinds file"),
        "{refused}"
    );
}
