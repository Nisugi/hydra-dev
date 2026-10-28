//! A Wizard front end macro file read: each line of a profile's `.Mac` into
//! a key of Hydra's set 0, the Wizard having one set.
//!
//! ```text
//! A A "attack "            Alt-A fills the input
//! C B ";bigshot setup"     Ctrl-B
//! K N 8 "\xn\r"            Keypad 8 sends `n`
//! K C 8 "tell familiar go n\r"   Ctrl-Keypad 8
//! ```
//!
//! The first word is the modifier, `A` for Alt and `C` for Ctrl; `K` is the
//! keypad, with its own modifier next (`N` none, `C` Ctrl, `A` Alt, `S`
//! Shift) and then the key: a digit, `.`, `+`, `-`, `*` or `/`. The text
//! is the Wrayth's, token for token (`\r` sends, `\x` clears, `\p` waits,
//! `@` and `\?` are said), so it is read as a Wrayth key is.

use super::Imported;
use super::wrayth::one;

/// Read `text`, a Wizard `.Mac` file: every key Hydra can bind, and what
/// it could not, in words for the player.
#[must_use]
pub fn read(text: &str) -> (Vec<Imported>, Vec<String>) {
    let mut keys = Vec::new();
    let mut said = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let Some((key, action)) = parse(line) else {
            said.push(format!("`{line}` is not a macro line, and was left out."));
            continue;
        };
        match one(&key, &action) {
            Ok(Some((chord, does))) => keys.push(Imported {
                set: 0,
                chord,
                does,
            }),
            Ok(None) => {}
            Err(why) => said.push(format!("{key}: {why}")),
        }
    }
    (keys, said)
}

/// One line as a Wrayth key name and its action text; `None` for a line
/// of another shape.
fn parse(line: &str) -> Option<(String, String)> {
    let (before, quoted) = line.split_once('"')?;
    let action = quoted.strip_suffix('"')?.to_owned();
    let words: Vec<&str> = before.split_whitespace().collect();
    let key = match words.as_slice() {
        ["A", key] => format!("Alt-{}", key.to_ascii_uppercase()),
        ["C", key] => format!("Ctrl-{}", key.to_ascii_uppercase()),
        ["K", held, key] => {
            let held = match *held {
                "N" => "",
                "C" => "Ctrl-",
                "A" => "Alt-",
                "S" => "Shift-",
                _ => return None,
            };
            format!("{held}Keypad {key}")
        }
        _ => return None,
    };
    Some((key, action))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Macro;

    #[test]
    fn alt_ctrl_and_keypad_lines_bind() {
        let text = "A A \"attack \"\nC B \";bigshot setup\"\nK N 8 \"\\xn\\r\"\nK C 8 \"tell familiar go n\\r\"\nK N . \"\\xup\\r\"\n";
        let (keys, said) = read(text);
        assert!(said.is_empty(), "{said:?}");
        let chords: Vec<String> = keys.iter().map(|k| k.chord.written()).collect();
        assert_eq!(
            chords,
            vec![
                "Alt+KeyA",
                "Ctrl+KeyB",
                "Numpad8",
                "Ctrl+Numpad8",
                "NumpadDecimal"
            ]
        );
        assert_eq!(keys[0].does, Macro::Fill("attack ".to_owned()));
        assert_eq!(keys[2].does, Macro::Send("n".to_owned()));
        assert!(keys.iter().all(|k| k.set == 0));
    }

    #[test]
    fn what_hydra_cannot_bind_is_said() {
        let text = "A I \"{injuries}\"\nC G \"get \\?\\rput \\? in my backpack\\r\"\nN 0 \"WL\"\n";
        let (keys, said) = read(text);
        assert!(keys.is_empty());
        assert_eq!(said.len(), 3, "{said:?}");
    }
}
