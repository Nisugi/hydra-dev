//! A terminal's key events named as the keys file names keys: by the
//! physical key, `KeyA`, `Digit1`, `Numpad8`, `ArrowUp`, `F3`, with the
//! modifiers held, and what the key types besides.
//!
//! A terminal reports characters, not keys, unless it speaks the kitty
//! keyboard protocol: a typed `!` is said to be `Digit1` with Shift, as on
//! a US keyboard. The numpad is told apart in the Windows console and in
//! the terminals that speak the kitty protocol; elsewhere it types digits.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

use crate::wire::{Key, Mods};

/// The physical key that types `c` on a US keyboard, and whether Shift is
/// held for it; a character no key there types is named by itself.
#[must_use]
pub fn us_key(c: char) -> (String, bool) {
    if c.is_ascii_alphabetic() {
        return (
            format!("Key{}", c.to_ascii_uppercase()),
            c.is_ascii_uppercase(),
        );
    }
    if c.is_ascii_digit() {
        return (format!("Digit{c}"), false);
    }
    let (name, shift) = match c {
        ' ' => ("Space", false),
        '-' => ("Minus", false),
        '_' => ("Minus", true),
        '=' => ("Equal", false),
        '+' => ("Equal", true),
        '[' => ("BracketLeft", false),
        '{' => ("BracketLeft", true),
        ']' => ("BracketRight", false),
        '}' => ("BracketRight", true),
        '\\' => ("Backslash", false),
        '|' => ("Backslash", true),
        ';' => ("Semicolon", false),
        ':' => ("Semicolon", true),
        '\'' => ("Quote", false),
        '"' => ("Quote", true),
        ',' => ("Comma", false),
        '<' => ("Comma", true),
        '.' => ("Period", false),
        '>' => ("Period", true),
        '/' => ("Slash", false),
        '?' => ("Slash", true),
        '`' => ("Backquote", false),
        '~' => ("Backquote", true),
        '!' => ("Digit1", true),
        '@' => ("Digit2", true),
        '#' => ("Digit3", true),
        '$' => ("Digit4", true),
        '%' => ("Digit5", true),
        '^' => ("Digit6", true),
        '&' => ("Digit7", true),
        '*' => ("Digit8", true),
        '(' => ("Digit9", true),
        ')' => ("Digit0", true),
        other => return (other.to_string(), false),
    };
    (name.to_owned(), shift)
}

/// The modifiers held, as the wire says them.
fn mods(modifiers: KeyModifiers) -> u8 {
    let bit = |held: bool, bit: u8| if held { bit } else { 0 };
    bit(modifiers.contains(KeyModifiers::CONTROL), Mods::CTRL)
        | bit(modifiers.contains(KeyModifiers::SHIFT), Mods::SHIFT)
        | bit(modifiers.contains(KeyModifiers::ALT), Mods::ALT)
        | bit(
            modifiers.contains(KeyModifiers::SUPER) || modifiers.contains(KeyModifiers::META),
            Mods::CMD,
        )
}

/// The numpad's key a code is, by the keys file's name, and what it types.
fn numpad(code: KeyCode) -> Option<(&'static str, Option<char>)> {
    Some(match code {
        KeyCode::Keypad0 => ("Numpad0", Some('0')),
        KeyCode::Keypad1 => ("Numpad1", Some('1')),
        KeyCode::Keypad2 => ("Numpad2", Some('2')),
        KeyCode::Keypad3 => ("Numpad3", Some('3')),
        KeyCode::Keypad4 => ("Numpad4", Some('4')),
        KeyCode::Keypad5 | KeyCode::KeypadBegin => ("Numpad5", Some('5')),
        KeyCode::Keypad6 => ("Numpad6", Some('6')),
        KeyCode::Keypad7 => ("Numpad7", Some('7')),
        KeyCode::Keypad8 => ("Numpad8", Some('8')),
        KeyCode::Keypad9 => ("Numpad9", Some('9')),
        KeyCode::KeypadMultiply => ("NumpadMultiply", Some('*')),
        KeyCode::KeypadPlus => ("NumpadAdd", Some('+')),
        KeyCode::KeypadComma => ("NumpadComma", Some(',')),
        KeyCode::KeypadMinus => ("NumpadSubtract", Some('-')),
        KeyCode::KeypadPeriod => ("NumpadDecimal", Some('.')),
        KeyCode::KeypadDivide => ("NumpadDivide", Some('/')),
        KeyCode::KeypadEqual => ("NumpadEqual", Some('=')),
        KeyCode::KeypadEnter => ("NumpadEnter", None),
        _ => return None,
    })
}

/// The numpad key a character from the numpad is, when the terminal said
/// it came from there (the kitty protocol's keypad flag).
fn keypad_char(c: char) -> Option<KeyCode> {
    Some(match c {
        '0' => KeyCode::Keypad0,
        '1' => KeyCode::Keypad1,
        '2' => KeyCode::Keypad2,
        '3' => KeyCode::Keypad3,
        '4' => KeyCode::Keypad4,
        '5' => KeyCode::Keypad5,
        '6' => KeyCode::Keypad6,
        '7' => KeyCode::Keypad7,
        '8' => KeyCode::Keypad8,
        '9' => KeyCode::Keypad9,
        '*' => KeyCode::KeypadMultiply,
        '+' => KeyCode::KeypadPlus,
        '-' => KeyCode::KeypadMinus,
        '.' => KeyCode::KeypadPeriod,
        '/' => KeyCode::KeypadDivide,
        '=' => KeyCode::KeypadEqual,
        ',' => KeyCode::KeypadComma,
        _ => return None,
    })
}

/// `event` as the wire says a key; `None` for a release, or a key that is
/// only a modifier or a media key.
#[must_use]
pub fn key(event: &KeyEvent) -> Option<Key> {
    if event.kind == KeyEventKind::Release {
        return None;
    }
    let mut held = mods(event.modifiers);
    let keypad = event.state.contains(KeyEventState::KEYPAD);
    let code = match event.code {
        KeyCode::Char(c) if keypad => keypad_char(c).unwrap_or(event.code),
        KeyCode::Enter if keypad => KeyCode::KeypadEnter,
        other => other,
    };
    if let Some((name, text)) = numpad(code) {
        return Some(Key {
            name: name.to_owned(),
            text: text.filter(|_| held & (Mods::CTRL | Mods::ALT | Mods::CMD) == 0),
            mods: Mods(held),
        });
    }
    let named = |name: &str| Some((name.to_owned(), None));
    let (name, text) = match code {
        KeyCode::Char(c) => {
            let (name, shift) = us_key(c);
            if shift || c.is_ascii_uppercase() {
                held |= Mods::SHIFT;
            }
            let commands = held & (Mods::CTRL | Mods::ALT | Mods::CMD) != 0;
            (name, (!commands).then_some(c))
        }
        KeyCode::Backspace => named("Backspace")?,
        KeyCode::Enter => named("Enter")?,
        KeyCode::Left => named("ArrowLeft")?,
        KeyCode::Right => named("ArrowRight")?,
        KeyCode::Up => named("ArrowUp")?,
        KeyCode::Down => named("ArrowDown")?,
        KeyCode::Home => named("Home")?,
        KeyCode::End => named("End")?,
        KeyCode::PageUp => named("PageUp")?,
        KeyCode::PageDown => named("PageDown")?,
        KeyCode::Tab => named("Tab")?,
        KeyCode::BackTab => {
            held |= Mods::SHIFT;
            named("Tab")?
        }
        KeyCode::Delete => named("Delete")?,
        KeyCode::Insert => named("Insert")?,
        KeyCode::F(n) => (format!("F{n}"), None),
        KeyCode::Esc => named("Escape")?,
        KeyCode::CapsLock => named("CapsLock")?,
        KeyCode::ScrollLock => named("ScrollLock")?,
        KeyCode::NumLock => named("NumLock")?,
        KeyCode::PrintScreen => named("PrintScreen")?,
        KeyCode::Pause => named("Pause")?,
        KeyCode::Menu => named("ContextMenu")?,
        _ => return None,
    };
    Some(Key {
        name,
        text,
        mods: Mods(held),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    /// A letter, a mark and a shifted mark are named by the key that types
    /// them, and type themselves; with Ctrl they type nothing.
    #[test]
    fn a_typed_character_is_named_by_its_key() {
        let a = key(&press(KeyCode::Char('a'), KeyModifiers::NONE)).expect("a key");
        assert_eq!(
            (a.name.as_str(), a.text, a.mods),
            ("KeyA", Some('a'), Mods(0))
        );
        let bang = key(&press(KeyCode::Char('!'), KeyModifiers::SHIFT)).expect("a key");
        assert_eq!(
            (bang.name.as_str(), bang.text, bang.mods),
            ("Digit1", Some('!'), Mods(Mods::SHIFT))
        );
        let big = key(&press(KeyCode::Char('A'), KeyModifiers::NONE)).expect("a key");
        assert_eq!(
            big.mods,
            Mods(Mods::SHIFT),
            "an uppercase letter holds Shift"
        );
        let ctrl_f = key(&press(KeyCode::Char('f'), KeyModifiers::CONTROL)).expect("a key");
        assert_eq!(
            (ctrl_f.name.as_str(), ctrl_f.text, ctrl_f.mods),
            ("KeyF", None, Mods(Mods::CTRL))
        );
    }

    /// The numpad is its own keys, whether the console said so or the kitty
    /// protocol's keypad flag did; Shift+Tab is Tab with Shift.
    #[test]
    fn the_numpad_is_its_own_keys() {
        let eight = key(&press(KeyCode::Keypad8, KeyModifiers::NONE)).expect("a key");
        assert_eq!((eight.name.as_str(), eight.text), ("Numpad8", Some('8')));
        let mut kitty = press(KeyCode::Char('8'), KeyModifiers::NONE);
        kitty.state = KeyEventState::KEYPAD;
        assert_eq!(key(&kitty).expect("a key").name, "Numpad8");
        let mut enter = press(KeyCode::Enter, KeyModifiers::NONE);
        enter.state = KeyEventState::KEYPAD;
        assert_eq!(key(&enter).expect("a key").name, "NumpadEnter");
        let back = key(&press(KeyCode::BackTab, KeyModifiers::SHIFT)).expect("a key");
        assert_eq!((back.name.as_str(), back.mods), ("Tab", Mods(Mods::SHIFT)));
        assert_eq!(
            key(&press(KeyCode::Pause, KeyModifiers::NONE))
                .expect("a key")
                .name,
            "Pause"
        );
    }

    /// A release is not a press.
    #[test]
    fn a_release_is_no_key() {
        let mut up = press(KeyCode::Char('a'), KeyModifiers::NONE);
        up.kind = KeyEventKind::Release;
        assert!(key(&up).is_none());
    }
}
