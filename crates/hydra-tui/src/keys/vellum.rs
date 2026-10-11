//! A Vellum keybinds file read: the keys of its `[user]` table, each a key
//! string and what it does, made Hydra's. Vellum has one set of keys; they
//! go into set 0.
//!
//! A key string is its modifiers, `ctrl+`, `alt+` and `shift+`, in any
//! order and case, then the key: a name (`enter`, `esc`, `page_up`, `left`,
//! `f3`), a numpad key (`num_8`, `num_plus`, or the older `num_+`), or a
//! single character, taken as the key that types it on a US keyboard (`]`
//! is `BracketRight`, `!` is Shift and `Digit1`).
//!
//! What it does is an action's name, made Hydra's action like it where
//! Hydra has one, or `{ macro_text = "..." }`, sent: its line ends at the
//! end dropped, and a `\r` inside it parting one command from the next. The
//! command line's own editing (`cursor_left` and the rest) is the command
//! line's, and is never bound.

use hydra_board::binding::{Action, Macro};
use hydra_board::keys::Chord;
use hydra_board::keys::wrayth::Imported;

/// Vellum's actions Hydra has one like, by Vellum's name.
const ACTIONS: [(&str, Action); 21] = [
    ("send_command", Action::SendOrRepeat),
    ("previous_command", Action::HistoryBack),
    ("next_command", Action::HistoryForward),
    ("send_last_command", Action::RepeatLast),
    ("send_second_last_command", Action::RepeatSecondLast),
    ("cursor_clear_line", Action::ClearInput),
    ("switch_current_window", Action::NextWindow),
    ("scroll_current_window_up_one", Action::ScrollLineUp),
    ("scroll_current_window_down_one", Action::ScrollLineDown),
    ("scroll_current_window_up_page", Action::ScrollPageUp),
    ("scroll_current_window_down_page", Action::ScrollPageDown),
    ("scroll_current_window_home", Action::ScrollTop),
    ("scroll_current_window_end", Action::ScrollBottom),
    ("start_search", Action::Find),
    ("next_search_match", Action::FindNext),
    ("prev_search_match", Action::FindPrevious),
    ("next_tab", Action::NextTab),
    ("prev_tab", Action::PreviousTab),
    ("next_unread_tab", Action::NextUnreadTab),
    ("target_next", Action::TargetNext),
    ("target_previous", Action::TargetPrevious),
];

/// Vellum's names for keys Hydra calls otherwise. The rest of its names --
/// `enter`, `tab`, `home`, `f1`, `num_8`, `pageup` -- are Hydra's own,
/// whatever their case.
const KEYS: [(&str, &str); 16] = [
    ("esc", "Escape"),
    ("left", "ArrowLeft"),
    ("right", "ArrowRight"),
    ("up", "ArrowUp"),
    ("down", "ArrowDown"),
    ("page_up", "PageUp"),
    ("page_down", "PageDown"),
    ("num_+", "NumpadAdd"),
    ("num_add", "NumpadAdd"),
    ("num_-", "NumpadSubtract"),
    ("num_subtract", "NumpadSubtract"),
    ("num_*", "NumpadMultiply"),
    ("num_times", "NumpadMultiply"),
    ("num_/", "NumpadDivide"),
    ("num_.", "NumpadDecimal"),
    ("num_period", "NumpadDecimal"),
];

/// Read `text`, a Vellum keybinds file: every key of its `[user]` table
/// Hydra can bind, in set 0, and what it could not, a line each in words
/// for the player.
#[must_use]
pub fn read(text: &str) -> (Vec<Imported>, Vec<String>) {
    let table = match toml::from_str::<toml::Table>(text) {
        Ok(table) => table,
        Err(why) => return (Vec::new(), vec![format!("It does not read: {why}")]),
    };
    let Some(toml::Value::Table(user)) = table.get("user") else {
        return (
            Vec::new(),
            vec!["It has no [user] keys to import.".to_owned()],
        );
    };
    let mut keys = Vec::new();
    let mut said = Vec::new();
    for (written, value) in user {
        match one(written, value) {
            Ok(Some((chord, does))) => keys.push(Imported {
                set: 0,
                chord,
                does,
            }),
            Ok(None) => {}
            Err(why) => said.push(format!("{written}: {why}")),
        }
    }
    (keys, said)
}

/// One key of the file and what it does, made Hydra's; `None` for one that
/// does nothing.
fn one(written: &str, value: &toml::Value) -> Result<Option<(Chord, Macro)>, String> {
    let chord = chord(written)?;
    if let Some(why) = chord.refused() {
        return Err(why);
    }
    let Some(does) = does(value)? else {
        return Ok(None);
    };
    does.check()?;
    Ok(Some((chord, does)))
}

/// A Vellum key string, `ctrl+alt+num_plus`, as a Hydra chord.
///
/// # Errors
///
/// A key Hydra has no name for, in words for the player.
pub fn chord(written: &str) -> Result<Chord, String> {
    let lower = written.trim().to_lowercase();
    let mut rest = lower.as_str();
    let mut held = 0;
    loop {
        if let Some(after) = rest
            .strip_prefix("ctrl+")
            .or_else(|| rest.strip_prefix("control+"))
        {
            held |= hydra_board::keys::CTRL;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("alt+") {
            held |= hydra_board::keys::ALT;
            rest = after;
        } else if let Some(after) = rest.strip_prefix("shift+") {
            held |= hydra_board::keys::SHIFT;
            rest = after;
        } else {
            break;
        }
    }
    let mut chars = rest.chars();
    let key = match (chars.next(), chars.next()) {
        (Some(c), None) => {
            let (name, shift) = crate::client_keys::us_key(c);
            if shift {
                held |= hydra_board::keys::SHIFT;
            }
            name
        }
        _ => KEYS
            .iter()
            .find(|(vellum, _)| *vellum == rest)
            .map_or(rest, |(_, hydra)| *hydra)
            .to_owned(),
    };
    // Read back as the keys file reads a key, so only a key Hydra knows is
    // taken.
    Chord::parse(&Chord::new(&key, held).written())
        .map_err(|_| format!("Hydra has no key like {rest}"))
}

/// What a key's value does, as a Hydra macro; `None` for nothing.
fn does(value: &toml::Value) -> Result<Option<Macro>, String> {
    match value {
        toml::Value::String(name) => action(name).map(|action| Some(Macro::Act(action))),
        toml::Value::Table(table) => match table.get("macro_text") {
            Some(toml::Value::String(text)) => sent(text),
            _ => Err("it is neither an action nor a macro_text".to_owned()),
        },
        _ => Err("it is neither an action nor a macro_text".to_owned()),
    }
}

/// The Hydra action like Vellum's action `name`.
fn action(name: &str) -> Result<Action, String> {
    let name = name.trim();
    if let Some((_, action)) = ACTIONS
        .iter()
        .find(|(vellum, _)| vellum.eq_ignore_ascii_case(name))
    {
        return Ok(*action);
    }
    if name.starts_with("cursor_") || matches!(name, "copy" | "paste" | "select_all") {
        return Err(format!(
            "{name} is the command line's own, done without a key bound"
        ));
    }
    Err(format!("Hydra has no action like {name}"))
}

/// A macro's text, sent: its line ends at the end dropped. One that names
/// Vellum's interact target, which Hydra has none of, is refused.
fn sent(text: &str) -> Result<Option<Macro>, String> {
    let text = text.trim_end_matches(['\r', '\n']);
    if text.contains("<target_id>") || text.contains("<target_noun>") {
        return Err("Hydra has no interact target to put in a macro".to_owned());
    }
    if text.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(Macro::Send(text.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(written: &str) -> String {
        chord(written)
            .map(|chord| chord.written())
            .unwrap_or_default()
    }

    /// Each kind of key string becomes the key Hydra names: modifiers in
    /// any order, the arrows and pages, the numpad by either spelling, a
    /// character by the key that types it.
    #[test]
    fn a_key_string_is_hydras_key() {
        assert_eq!(key("num_8"), "Numpad8");
        assert_eq!(key("num_0"), "Numpad0");
        assert_eq!(key("ctrl+num_plus"), "Ctrl+NumpadAdd");
        assert_eq!(key("ctrl+num_+"), "Ctrl+NumpadAdd", "the older spelling");
        assert_eq!(key("num_minus"), "NumpadSubtract");
        assert_eq!(key("num_multiply"), "NumpadMultiply");
        assert_eq!(key("num_divide"), "NumpadDivide");
        assert_eq!(key("num_decimal"), "NumpadDecimal");
        assert_eq!(key("num_period"), "NumpadDecimal");
        assert_eq!(key("num_enter"), "NumpadEnter");
        assert_eq!(key("alt+page_up"), "Alt+PageUp");
        assert_eq!(key("ctrl+pagedown"), "Ctrl+PageDown");
        assert_eq!(key("shift+f3"), "Shift+F3");
        assert_eq!(key("ctrl+alt+left"), "Ctrl+Alt+ArrowLeft");
        assert_eq!(key("Alt+Ctrl+Up"), "Ctrl+Alt+ArrowUp", "any order and case");
        assert_eq!(key("esc"), "Escape");
        assert_eq!(key("ctrl+f"), "Ctrl+KeyF");
        assert_eq!(key("alt+]"), "Alt+BracketRight");
        assert_eq!(key("alt+!"), "Shift+Alt+Digit1");
        assert_eq!(key("ctrl+1"), "Ctrl+Digit1");
        assert!(chord("ctrl+hyper").is_err());
    }

    /// A file's `[user]` keys: a macro sent, its line end dropped; an
    /// action made Hydra's; and what Hydra cannot bind said, each by name.
    #[test]
    fn a_files_user_keys_are_read() {
        let text = r#"
[app]
quit = "ctrl+c"

[user]
num_8 = { macro_text = "n\r" }
"ctrl+num_+" = { macro_text = "stance off\rattack\r" }
"ctrl+f" = "start_search"
up = "previous_command"
"alt+page_up" = "scroll_current_window_up_one"
right = "cursor_right"
f12 = "toggle_performance_stats"
enter = "send_command"
f5 = { macro_text = "attack <target_id>\r" }
a = { macro_text = "look\r" }
"#;
        let (keys, said) = read(text);
        let does = |written: &str| {
            let chord = chord(written).ok()?;
            keys.iter()
                .find(|key| key.chord == chord)
                .map(|key| key.does.clone())
        };
        assert!(keys.iter().all(|key| key.set == 0));
        assert_eq!(does("num_8"), Some(Macro::Send("n".to_owned())));
        assert_eq!(
            does("ctrl+num_plus"),
            Some(Macro::Send("stance off\rattack".to_owned()))
        );
        assert_eq!(does("ctrl+f"), Some(Macro::Act(Action::Find)));
        assert_eq!(does("up"), Some(Macro::Act(Action::HistoryBack)));
        assert_eq!(does("alt+page_up"), Some(Macro::Act(Action::ScrollLineUp)));
        assert_eq!(keys.len(), 5, "{keys:?}");
        for named in ["right", "f12", "enter", "f5", "a"] {
            assert!(
                said.iter().any(|why| why.starts_with(&format!("{named}:"))),
                "{named} said: {said:?}"
            );
        }
        assert_eq!(said.len(), 5, "{said:?}");
    }

    /// A file that does not read, or has no `[user]`, imports nothing and
    /// says why.
    #[test]
    fn a_file_with_no_user_keys_says_so() {
        let (keys, said) = read("[user\n");
        assert!(keys.is_empty());
        assert!(said[0].starts_with("It does not read"), "{said:?}");
        let (keys, said) = read("[app]\nquit = \"ctrl+c\"\n");
        assert!(keys.is_empty());
        assert_eq!(said, ["It has no [user] keys to import."]);
    }
}
