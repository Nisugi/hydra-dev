use super::*;
use egui::Key;

/// A key egui has no name for binds by its winit name, the fork catching
/// it; `NumLock`, the numpad's switch (Clear's name on a Mac), is refused and
/// told why; a name nobody knows, and a modifier nobody has, are told so.
#[test]
fn a_key_egui_cannot_name_binds_and_numlock_does_not() {
    for (typed, written) in [
        ("pause", "Pause"),
        ("ctrl+ScrollLock", "Ctrl+ScrollLock"),
        ("PrintScreen", "PrintScreen"),
        ("capslock", "CapsLock"),
        ("ContextMenu", "ContextMenu"),
    ] {
        assert_eq!(
            Chord::parse(typed).map(|chord| chord.written()),
            Ok(written.to_owned())
        );
    }
    assert_eq!(capturable().len(), 5);
    for switch in ["NumLock", "Clear"] {
        let Err(why) = Chord::parse(switch) else {
            panic!("{switch} is the numpad's switch");
        };
        assert!(why.contains("switches the numpad"), "{why}");
    }
    assert!(Chord::parse("Blarg").is_err());
    assert!(Chord::parse("hyper+F1").is_err());
}

/// A press the fork's key capture caught is a chord with its modifiers; a
/// release is none.
#[test]
fn a_captured_press_is_a_chord() {
    let event = |pressed| eframe::CapturedKeyEvent {
        physical_key: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::ScrollLock),
        pressed,
        repeat: false,
        modifiers: Modifiers::ALT,
    };
    assert_eq!(
        captured_chord(&event(true)).map(|chord| chord.written()),
        Some("Alt+ScrollLock".to_owned())
    );
    assert_eq!(captured_chord(&event(false)), None);
}

#[test]
fn egui_keys_are_named_as_winit_names_them() {
    assert_eq!(winit_name(Key::A).as_deref(), Some("KeyA"));
    assert_eq!(winit_name(Key::Num1).as_deref(), Some("Digit1"));
    assert_eq!(winit_name(Key::F13).as_deref(), Some("F13"));
    assert_eq!(winit_name(Key::ArrowUp).as_deref(), Some("ArrowUp"));
    assert_eq!(winit_name(Key::Equals).as_deref(), Some("Equal"));
    assert_eq!(winit_name(Key::Plus), None, "a character, not a key");
    for modifier in [
        Key::ShiftLeft,
        Key::ShiftRight,
        Key::ControlLeft,
        Key::ControlRight,
        Key::AltLeft,
        Key::AltRight,
        Key::SuperLeft,
        Key::SuperRight,
    ] {
        assert_eq!(
            winit_name(modifier),
            None,
            "{modifier:?} is held, not bound"
        );
    }
}

/// A bound key's press is taken from the input, so the command input never
/// sees it; an unbound one is left.
#[test]
fn a_bound_press_is_taken_and_the_rest_left() {
    let (keybinds, _) = Keybinds::read("[keys]\nF5 = \"look\"\n");
    let press = |key| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let mut input = egui::InputState::default();
    input.events = vec![press(Key::F5), press(Key::A)];
    assert_eq!(
        keybinds.of(None).take(&mut input, |_| false),
        [Macro::Send("look".to_owned())]
    );
    assert_eq!(input.events, [press(Key::A)]);
}

/// A held key's repeats do a send again, and an action that steps; a
/// switch and a fill once a press. Every repeat of a bound key is still
/// taken from the input.
#[test]
fn a_held_key_repeats_a_send_and_a_step_but_not_a_switch() {
    let (keybinds, _) = Keybinds::read(
        "[keys]
F5 = \"look\"
F6 = { fill = \"prep 111 \" }
F7 = { action = \"lock\" }
F8 = { action = \"scroll_page_up\" }
",
    );
    let held = |key| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: true,
        modifiers: Modifiers::NONE,
    };
    let mut input = egui::InputState::default();
    input.events = vec![held(Key::F5), held(Key::F6), held(Key::F7), held(Key::F8)];
    assert_eq!(
        keybinds.of(None).take(&mut input, |_| false),
        [
            Macro::Send("look".to_owned()),
            Macro::Act(Action::ScrollPageUp)
        ]
    );
    assert!(input.events.is_empty(), "every repeat is taken");
}

/// Targeting is done once a press: held, the next target would be asked
/// for again before the game has said which is targeted, the same one each
/// time; and clearing it again does nothing more.
#[test]
fn a_held_targeting_key_does_not_repeat() {
    let (keybinds, _) = Keybinds::read(
        "[keys]
Tab = { action = \"target_next\" }
F9 = { action = \"target_clear\" }
",
    );
    let held = |key| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: true,
        modifiers: Modifiers::NONE,
    };
    let press = |key| egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let mut input = egui::InputState::default();
    input.events = vec![press(Key::Tab), press(Key::F9)];
    assert_eq!(
        keybinds.of(None).take(&mut input, |_| false),
        [
            Macro::Act(Action::TargetNext),
            Macro::Act(Action::TargetClear)
        ],
        "bound, and done on a press"
    );
    input.events = vec![held(Key::Tab), held(Key::F9)];
    assert!(keybinds.of(None).take(&mut input, |_| false).is_empty());
}

/// A numpad press the fork caught is a chord, named as winit names it, to
/// be done by the window with the keyboard; one it let through to be typed
/// is none.
#[test]
fn a_caught_numpad_press_is_a_chord() {
    let event = |consumed| eframe::NumpadKeyEvent {
        physical_key: winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Numpad8),
        consumed,
        numlock_on: Some(false),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
        character: None,
    };
    assert_eq!(numpad_caught(&event(true)), Chord::parse("Numpad8").ok());
    assert_eq!(numpad_caught(&event(false)), None, "typed instead");
}

/// Every key egui names is one the board knows, by the same winit name and
/// in egui's order, and the board knows no other: a key the file takes is a
/// key the window can see.
#[test]
fn the_board_knows_every_key_egui_names() {
    let named: Vec<String> = Key::ALL.iter().filter_map(|key| winit_name(*key)).collect();
    assert_eq!(named, hydra_board::keys::KNOWN);
}

/// The keys the fork catches are the ones the board names as caught.
#[test]
fn the_fork_catches_the_keys_the_board_names() {
    assert_eq!(CAPTURED.map(|(name, _)| name), hydra_board::keys::CAPTURED);
}
