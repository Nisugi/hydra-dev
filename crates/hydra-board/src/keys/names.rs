//! The keys' names: each key by the name winit gives its physical code,
//! which keys type, the numpad's names in Hydra's eframe fork, and the keys
//! egui has no name for, which the fork catches for Hydra.

/// The keys that type, by winit name.
pub(super) const TYPING: &[&str] = &[
    "KeyA",
    "KeyB",
    "KeyC",
    "KeyD",
    "KeyE",
    "KeyF",
    "KeyG",
    "KeyH",
    "KeyI",
    "KeyJ",
    "KeyK",
    "KeyL",
    "KeyM",
    "KeyN",
    "KeyO",
    "KeyP",
    "KeyQ",
    "KeyR",
    "KeyS",
    "KeyT",
    "KeyU",
    "KeyV",
    "KeyW",
    "KeyX",
    "KeyY",
    "KeyZ",
    "Digit0",
    "Digit1",
    "Digit2",
    "Digit3",
    "Digit4",
    "Digit5",
    "Digit6",
    "Digit7",
    "Digit8",
    "Digit9",
    "Minus",
    "Equal",
    "Comma",
    "Period",
    "Slash",
    "Backslash",
    "Semicolon",
    "Quote",
    "Backquote",
    "BracketLeft",
    "BracketRight",
    "Space",
];

/// The sixteen numpad keys: winit's name, and the fork's.
pub const NUMPAD: &[(&str, &str)] = &[
    ("Numpad0", "num_0"),
    ("Numpad1", "num_1"),
    ("Numpad2", "num_2"),
    ("Numpad3", "num_3"),
    ("Numpad4", "num_4"),
    ("Numpad5", "num_5"),
    ("Numpad6", "num_6"),
    ("Numpad7", "num_7"),
    ("Numpad8", "num_8"),
    ("Numpad9", "num_9"),
    ("NumpadAdd", "num_plus"),
    ("NumpadSubtract", "num_minus"),
    ("NumpadMultiply", "num_multiply"),
    ("NumpadDivide", "num_divide"),
    ("NumpadEnter", "num_enter"),
    ("NumpadDecimal", "num_decimal"),
];

/// Keys egui has no name for, which Hydra's eframe fork catches before egui
/// sees them when Hydra asks: their winit names.
pub const CAPTURED: [&str; 5] = [
    "Pause",
    "ScrollLock",
    "PrintScreen",
    "CapsLock",
    "ContextMenu",
];

/// Every key egui names, as winit names its physical code, in egui's order:
/// the keys the window sees besides the numpad's and the [`CAPTURED`].
/// Not `Plus`, `Colon` and the rest egui calls keys that are characters.
pub const KNOWN: [&str; 107] = [
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "Escape",
    "Tab",
    "Backspace",
    "Enter",
    "Insert",
    "Delete",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Space",
    "Comma",
    "Minus",
    "Period",
    "Equal",
    "Semicolon",
    "BracketLeft",
    "BracketRight",
    "Backquote",
    "Backslash",
    "Slash",
    "Quote",
    "Digit0",
    "Digit1",
    "Digit2",
    "Digit3",
    "Digit4",
    "Digit5",
    "Digit6",
    "Digit7",
    "Digit8",
    "Digit9",
    "KeyA",
    "KeyB",
    "KeyC",
    "KeyD",
    "KeyE",
    "KeyF",
    "KeyG",
    "KeyH",
    "KeyI",
    "KeyJ",
    "KeyK",
    "KeyL",
    "KeyM",
    "KeyN",
    "KeyO",
    "KeyP",
    "KeyQ",
    "KeyR",
    "KeyS",
    "KeyT",
    "KeyU",
    "KeyV",
    "KeyW",
    "KeyX",
    "KeyY",
    "KeyZ",
    "F1",
    "F2",
    "F3",
    "F4",
    "F5",
    "F6",
    "F7",
    "F8",
    "F9",
    "F10",
    "F11",
    "F12",
    "F13",
    "F14",
    "F15",
    "F16",
    "F17",
    "F18",
    "F19",
    "F20",
    "F21",
    "F22",
    "F23",
    "F24",
    "F25",
    "F26",
    "F27",
    "F28",
    "F29",
    "F30",
    "F31",
    "F32",
    "F33",
    "F34",
    "F35",
    "BrowserBack",
    "ShiftLeft",
    "ShiftRight",
    "ControlLeft",
    "ControlRight",
    "AltLeft",
    "AltRight",
    "SuperLeft",
    "SuperRight",
    "IntlBackslash",
];

/// The winit name `key` is written as, checked: a key this build can see.
pub(super) fn known(key: &str) -> Result<String, String> {
    if let Some((winit, _)) = NUMPAD
        .iter()
        .find(|(winit, fork)| winit.eq_ignore_ascii_case(key) || fork.eq_ignore_ascii_case(key))
    {
        return Ok((*winit).to_owned());
    }
    if let Some(name) = KNOWN.iter().find(|name| name.eq_ignore_ascii_case(key)) {
        return Ok((*name).to_owned());
    }
    if let Some(name) = CAPTURED.iter().find(|name| name.eq_ignore_ascii_case(key)) {
        return Ok((*name).to_owned());
    }
    if key.eq_ignore_ascii_case("NumLock") || key.eq_ignore_ascii_case("Clear") {
        return Err(format!(
            "{key} switches the numpad between typing and its keys (NumLock; Clear on a Mac), and is bound to nothing."
        ));
    }
    Err(format!(
        "{key} is not a key winit names; a key is named by its winit code, such as Numpad8, F13 or KeyA."
    ))
}

/// Whether the key of this name types something when pressed. A bound
/// key that does is taken with what it typed: egui sends a letter's text
/// beside its press unless Ctrl or Cmd is held, so Alt+C did its macro and
/// typed a `c` as well.
#[must_use]
pub fn types(key: &str) -> bool {
    TYPING.contains(&key)
}
