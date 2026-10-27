//! The keys' names as the window sees them: each egui key by the name winit
//! gives its physical code, and the keys egui has no name for, which the
//! fork catches for Hydra, by their codes. The names themselves, which keys
//! type and the numpad's are `hydra_board::keys`'s.

use std::collections::HashSet;

use egui::Key;
use winit::keyboard::KeyCode;

use super::{Chord, ChordOf};

/// Keys egui has no name for, which Hydra's eframe fork catches before egui
/// sees them when Hydra asks (`eframe::Frame::set_key_capture`): their
/// winit names and codes.
pub(super) const CAPTURED: [(&str, KeyCode); 5] = [
    ("Pause", KeyCode::Pause),
    ("ScrollLock", KeyCode::ScrollLock),
    ("PrintScreen", KeyCode::PrintScreen),
    ("CapsLock", KeyCode::CapsLock),
    ("ContextMenu", KeyCode::ContextMenu),
];

/// The key winit calls `NumLock`: `NumLock` itself, the operating system's
/// switch for the numpad, on Windows and Linux; macOS's Clear key, which is
/// Hydra's switch for it there. Bound to nothing either way.
pub(crate) const NUM_LOCK: KeyCode = KeyCode::NumLock;

/// winit's name for the physical key egui calls `key`: `KeyA` for `A`,
/// `Digit1` for `Num1`, the same name for the function keys, the arrows and
/// the rest; `None` for an egui key that is a character and not a key
/// (`Plus`, `Colon`, `Pipe`...), and for a modifier.
///
/// **A modifier is held, not bound.** egui reports Shift, Ctrl, Alt and
/// Super (Command on a Mac, the Windows key elsewhere), left and right, as
/// presses of their own, before the key pressed with them. Named, the first
/// press of Alt+1 was taken for the key, `Alt+AltLeft`; unnamed, it is
/// passed over, and the key after it is the one bound, with Alt held.
pub(crate) fn winit_name(key: Key) -> Option<String> {
    if is_modifier(key) {
        return None;
    }
    let name = format!("{key:?}");
    if name.len() == 1 {
        return Some(format!("Key{name}"));
    }
    if let Some(digit) = name.strip_prefix("Num")
        && digit.len() == 1
    {
        return Some(format!("Digit{digit}"));
    }
    let renamed = match key {
        Key::Equals => "Equal",
        Key::Backtick => "Backquote",
        Key::OpenBracket => "BracketLeft",
        Key::CloseBracket => "BracketRight",
        Key::Plus
        | Key::Colon
        | Key::Pipe
        | Key::Questionmark
        | Key::Exclamationmark
        | Key::OpenCurlyBracket
        | Key::CloseCurlyBracket
        | Key::Copy
        | Key::Cut
        | Key::Paste => return None,
        _ => return Some(name),
    };
    Some(renamed.to_owned())
}

/// Whether `key` is a modifier: Shift, Ctrl, Alt or Super, either side.
fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
    )
}

/// The chord a numpad press is, its key named as winit names it; `None` for
/// a release, or a key with no code.
pub(crate) fn numpad_chord(event: &eframe::NumpadKeyEvent) -> Option<Chord> {
    if !event.pressed {
        return None;
    }
    let winit::keyboard::PhysicalKey::Code(code) = event.physical_key else {
        return None;
    };
    Some(Chord::of(&format!("{code:?}"), event.modifiers))
}

/// The chord of a numpad press the fork caught, to be done as the window
/// with the keyboard binds it; `None` for one let through to be typed.
pub(crate) fn numpad_caught(event: &eframe::NumpadKeyEvent) -> Option<Chord> {
    if !event.consumed {
        return None;
    }
    numpad_chord(event)
}

/// Every key egui has no name for that a binding may use: what the fork
/// catches while the Keys page waits for a key, so it can take one.
pub(crate) fn capturable() -> HashSet<winit::keyboard::KeyCode> {
    CAPTURED.iter().map(|(_, code)| *code).collect()
}

/// The chord a press the fork's key capture caught is; `None` for a
/// release, or a key with no code.
pub(crate) fn captured_chord(event: &eframe::CapturedKeyEvent) -> Option<Chord> {
    if !event.pressed {
        return None;
    }
    let winit::keyboard::PhysicalKey::Code(code) = event.physical_key else {
        return None;
    };
    Some(Chord::of(&format!("{code:?}"), event.modifiers))
}
