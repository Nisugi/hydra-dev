//! Vellum's keybinds read: a `keybinds.toml` of Vellum's -- its global one,
//! a character's, or a named set -- into Hydra's set 0, since Vellum has no
//! macro sets.
//!
//! | Vellum | Hydra |
//! |---|---|
//! | `[user]`, or a named set's keys at the top of its file | the keys |
//! | `[app]`'s `start_search`, `next_search_match`, `prev_search_match` | Find, Find next, Find previous |
//! | a key, `ctrl+alt+f5`, `num_8`, `page_up`, `[` | its winit name: `Ctrl+Alt+F5`, `Numpad8`, `PageUp`, `BracketLeft` |
//! | `{ macro_text = "..." }` | a send macro: `\r` between commands and `s2` a wait, as in Vellum; sent with or without a last `\r`, as Vellum sends it |
//! | an action | Hydra's action for the same ([`ACTIONS`]) |
//!
//! **Vellum's own defaults are left.** Vellum writes its shipped keys into
//! every player's global file, so a key found at one of them is Vellum's,
//! not the player's, and keeps what Hydra has it do. What the player
//! changed is brought.
//!
//! Not carried, each said: an action Hydra's keys have none for -- the
//! command line's editing, which Hydra's input does itself on its own keys;
//! reading aloud, the sound and performance switches, interact mode, a
//! controller's; a macro naming `<target_id>` or `<target_noun>`, which
//! Hydra has no target for; a key Hydra refuses, one that types. `[menu]`,
//! the keys of Vellum's menus, is said where the player changed it, since
//! Hydra's menus take their own keys.

use super::binding::{Action, Macro};
use super::{ALT, CTRL, Chord, Imported, SHIFT};

/// What a Vellum keybinds file brought.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Read {
    /// The keys Hydra can bind, every one in set 0.
    pub(crate) keys: Vec<Imported>,
    /// What it could not, in words for the player.
    pub(crate) said: Vec<String>,
    /// How many keys were still at Vellum's own defaults, and so left.
    pub(crate) defaults: usize,
}

/// Vellum's actions Hydra's keys have one for.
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

/// Vellum's actions that Hydra's command line and Find bar do themselves,
/// on their own keys.
const ITS_OWN: [&str; 13] = [
    "cursor_left",
    "cursor_right",
    "cursor_word_left",
    "cursor_word_right",
    "cursor_home",
    "cursor_end",
    "cursor_backspace",
    "cursor_delete",
    "cursor_delete_word",
    "copy",
    "paste",
    "select_all",
    "clear_search",
];

/// Vellum's other spellings of a key, and the one it reads them as.
const SPELLINGS: [(&str, &str); 12] = [
    ("escape", "esc"),
    ("pageup", "page_up"),
    ("pagedown", "page_down"),
    ("num_+", "num_plus"),
    ("num_add", "num_plus"),
    ("num_-", "num_minus"),
    ("num_subtract", "num_minus"),
    ("num_*", "num_multiply"),
    ("num_times", "num_multiply"),
    ("num_/", "num_divide"),
    ("num_.", "num_decimal"),
    ("num_period", "num_decimal"),
];

/// Vellum's names for keys that are not a letter, a digit, a mark, an F key
/// or the numpad's, and Hydra's. The numpad's are the same in both:
/// `num_8`, `num_plus`.
const KEYS: [(&str, &str); 15] = [
    ("enter", "Enter"),
    ("backspace", "Backspace"),
    ("delete", "Delete"),
    ("insert", "Insert"),
    ("tab", "Tab"),
    ("esc", "Escape"),
    ("space", "Space"),
    ("left", "ArrowLeft"),
    ("right", "ArrowRight"),
    ("up", "ArrowUp"),
    ("down", "ArrowDown"),
    ("home", "Home"),
    ("end", "End"),
    ("page_up", "PageUp"),
    ("page_down", "PageDown"),
];

/// The marks a key types with no Shift, and the key's name.
const MARKS: [(char, &str); 11] = [
    ('`', "Backquote"),
    ('-', "Minus"),
    ('=', "Equal"),
    ('[', "BracketLeft"),
    (']', "BracketRight"),
    ('\\', "Backslash"),
    (';', "Semicolon"),
    ('\'', "Quote"),
    (',', "Comma"),
    ('.', "Period"),
    ('/', "Slash"),
];

/// Vellum's shipped `[user]` keys that do one of its actions, and one it
/// shipped before (`ctrl+w`, once `cursor_delete`).
const DEFAULT_ACTIONS: [(&str, &str); 37] = [
    ("right", "cursor_right"),
    ("left", "cursor_left"),
    ("up", "previous_command"),
    ("down", "next_command"),
    ("home", "cursor_home"),
    ("end", "cursor_end"),
    ("backspace", "cursor_backspace"),
    ("delete", "cursor_delete"),
    ("enter", "send_command"),
    ("tab", "switch_current_window"),
    ("ctrl+left", "cursor_word_left"),
    ("ctrl+right", "cursor_word_right"),
    ("ctrl+w", "cursor_delete_word"),
    ("ctrl+w", "cursor_delete"),
    ("ctrl+r", "send_last_command"),
    ("ctrl+t", "send_second_last_command"),
    ("page_up", "scroll_current_window_up_page"),
    ("page_down", "scroll_current_window_down_page"),
    ("alt+page_up", "scroll_current_window_up_one"),
    ("alt+page_down", "scroll_current_window_down_one"),
    ("ctrl+f", "start_search"),
    ("f3", "next_search_match"),
    ("shift+f3", "prev_search_match"),
    ("esc", "clear_search"),
    ("ctrl+page_up", "prev_search_match"),
    ("ctrl+page_down", "next_search_match"),
    ("f12", "toggle_performance_stats"),
    ("f6", "interact_mode"),
    ("ctrl+alt+left", "tts_previous"),
    ("ctrl+alt+right", "tts_next"),
    ("ctrl+alt+up", "tts_next_unread"),
    ("ctrl+alt+down", "tts_stop"),
    ("f7", "tts_increase_volume"),
    ("f8", "tts_decrease_volume"),
    ("f9", "tts_increase_rate"),
    ("f10", "tts_decrease_rate"),
    ("f11", "tts_mute_toggle"),
];

/// The rest of Vellum's shipped `[user]` keys: the numpad's macros, their
/// text without the last `\r`.
const DEFAULT_MACROS: [(&str, &str); 15] = [
    ("num_1", "sw"),
    ("num_2", "s"),
    ("num_3", "se"),
    ("num_4", "w"),
    ("num_5", "out"),
    ("num_6", "e"),
    ("num_7", "nw"),
    ("num_8", "n"),
    ("num_9", "ne"),
    ("num_0", "down"),
    ("num_decimal", "up"),
    ("num_plus", "look"),
    ("num_minus", "info"),
    ("num_multiply", "exp"),
    ("num_divide", "health"),
];

/// Vellum's shipped `[app]`: each action and its key.
const DEFAULT_APP: [(&str, &str); 5] = [
    ("quit", "ctrl+c"),
    ("start_search", "ctrl+f"),
    ("next_search_match", "ctrl+pagedown"),
    ("prev_search_match", "ctrl+pageup"),
    ("close_window", "esc"),
];

/// Vellum's `[menu]` as it ships: each of its menus' actions and its key.
const DEFAULT_MENU: [(&str, &str); 26] = [
    ("navigate_up", "up"),
    ("navigate_down", "down"),
    ("navigate_left", "left"),
    ("navigate_right", "right"),
    ("page_up", "pageup"),
    ("page_down", "pagedown"),
    ("home", "home"),
    ("end", "end"),
    ("next_field", "tab"),
    ("previous_field", "shift+tab"),
    ("select", "enter"),
    ("cancel", "esc"),
    ("save", "ctrl+s"),
    ("delete", "delete"),
    ("select_all", "ctrl+a"),
    ("copy", "ctrl+c"),
    ("cut", "ctrl+x"),
    ("paste", "ctrl+v"),
    ("toggle", "space"),
    ("toggle_filter", "f"),
    ("add", "a"),
    ("edit", "e"),
    ("move_up", "shift+up"),
    ("move_down", "shift+down"),
    ("cycle_forward", "right"),
    ("cycle_backward", "left"),
];

/// A key as Vellum writes it, read as Vellum reads it: lowercased, its
/// modifiers before it in any order, its name in one spelling.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Spelled {
    /// The modifiers held: [`CTRL`], [`SHIFT`], [`ALT`].
    held: u8,
    /// The key's name, as Vellum spells it now: `page_up`, `num_plus`, `a`.
    name: String,
}

impl Spelled {
    /// `key` as Vellum reads it; `None` for one with no key in it.
    fn of(key: &str) -> Option<Self> {
        let mut rest = key.to_lowercase();
        let mut held = 0;
        loop {
            let modifier = [
                ("ctrl+", CTRL),
                ("control+", CTRL),
                ("alt+", ALT),
                ("shift+", SHIFT),
            ]
            .into_iter()
            .find_map(|(word, bit)| {
                rest.strip_prefix(word)
                    .filter(|after| !after.is_empty())
                    .map(|after| (after.to_owned(), bit))
            });
            let Some((after, bit)) = modifier else {
                break;
            };
            rest = after;
            held |= bit;
        }
        let name = SPELLINGS
            .iter()
            .find(|(other, _)| *other == rest)
            .map_or(rest, |(_, spelled)| (*spelled).to_owned());
        (!name.is_empty()).then_some(Self { held, name })
    }

    /// The key as a Hydra chord.
    fn chord(&self) -> Result<Chord, String> {
        let name = &self.name;
        let mut chars = name.chars();
        let hydra = match (chars.next(), chars.next()) {
            (Some(letter), None) if letter.is_ascii_alphabetic() => {
                format!("Key{}", letter.to_ascii_uppercase())
            }
            (Some(digit), None) if digit.is_ascii_digit() => format!("Digit{digit}"),
            (Some(mark), None) => MARKS
                .iter()
                .find(|(typed, _)| *typed == mark)
                .map(|(_, key)| (*key).to_owned())
                .ok_or_else(|| {
                    format!(
                        "Hydra names a key, not the mark it types: bind the key that types \
                         {mark}, with Shift if it takes it"
                    )
                })?,
            _ => KEYS
                .iter()
                .find(|(vellum, _)| vellum == name)
                .map(|(_, key)| (*key).to_owned())
                .or_else(|| {
                    let function = name
                        .strip_prefix('f')
                        .is_some_and(|number| number.parse::<u8>().is_ok());
                    (function || name.starts_with("num_")).then(|| name.to_uppercase())
                })
                .ok_or_else(|| format!("Hydra has no key called {name}"))?,
        };
        let mut written = String::new();
        for (bit, word) in [(CTRL, "Ctrl+"), (SHIFT, "Shift+"), (ALT, "Alt+")] {
            if self.held & bit != 0 {
                written.push_str(word);
            }
        }
        written.push_str(&hydra);
        Chord::parse(&written).map_err(|_| format!("Hydra has no key called {name}"))
    }
}

/// What a Vellum key does: one of its actions, or a macro's text without
/// its last `\r`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Bound {
    /// An action, by Vellum's name.
    Action(String),
    /// A macro's text.
    Text(String),
}

impl Bound {
    /// A `[user]` value: an action's name, or `{ macro_text = "..." }`.
    fn of(value: &toml::Value) -> Option<Self> {
        match value {
            toml::Value::String(action) => Some(Self::Action(action.clone())),
            toml::Value::Table(table) => table
                .get("macro_text")
                .and_then(toml::Value::as_str)
                .map(|text| Self::Text(text.trim_end_matches(['\r', '\n']).to_owned())),
            _ => None,
        }
    }

    /// What it does in Hydra; `None` for a macro with nothing in it.
    fn does(&self) -> Result<Option<Macro>, String> {
        match self {
            Self::Action(name) => {
                if let Some((_, action)) = ACTIONS.iter().find(|(vellum, _)| vellum == name) {
                    return Ok(Some(Macro::Act(*action)));
                }
                if ITS_OWN.contains(&name.as_str()) {
                    return Err(format!(
                        "{name}: Hydra's command line does this itself, on its own keys"
                    ));
                }
                Err(format!("Hydra has no key action for {name}"))
            }
            Self::Text(text) => {
                if text.contains("<target_id>") || text.contains("<target_noun>") {
                    return Err(
                        "Hydra has no <target_id> or <target_noun> to put in a macro".to_owned(),
                    );
                }
                // A `\r` written in a TOML string that keeps it as written
                // breaks one command from the next as a real one does.
                let text = text.replace("\\r", "\r").replace('\n', "\r");
                let text = text.trim_matches('\r');
                if text.trim().is_empty() {
                    return Ok(None);
                }
                let does = Macro::Send(text.to_owned());
                does.check()?;
                Ok(Some(does))
            }
        }
    }

    /// Whether `key` doing this is one of Vellum's shipped `[user]` keys.
    fn shipped(&self, key: &Spelled) -> bool {
        let at = |written: &str| Spelled::of(written).as_ref() == Some(key);
        match self {
            Self::Action(name) => DEFAULT_ACTIONS
                .iter()
                .any(|(written, action)| action == name && at(written)),
            Self::Text(text) => DEFAULT_MACROS
                .iter()
                .any(|(written, sent)| sent == text && at(written)),
        }
    }
}

/// Read `text`, a Vellum keybinds file: every key Hydra can bind that the
/// player made their own, and what it could not, in words for the player.
///
/// # Errors
///
/// It is not TOML, so not one of Vellum's files.
pub(crate) fn read(text: &str) -> Result<Read, String> {
    let file: toml::Table = text
        .parse()
        .map_err(|why: toml::de::Error| format!("not a Vellum keybinds file: {}", why.message()))?;
    let mut read = Read::default();
    // A keybinds file keeps the player's keys under [user]; a named set, at
    // the top of its file.
    let user = file.get("user").and_then(toml::Value::as_table);
    let top = file
        .iter()
        .filter(|(_, value)| value.is_str() || value.get("macro_text").is_some());
    for (key, value) in user.into_iter().flatten().chain(top) {
        read.user(key, value);
    }
    let app = file
        .get("app")
        .or_else(|| file.get("global"))
        .and_then(toml::Value::as_table);
    for (action, key) in app.into_iter().flatten() {
        read.app(action, key);
    }
    if let Some(menu) = file.get("menu").and_then(toml::Value::as_table) {
        read.menu(menu);
    }
    Ok(read)
}

impl Read {
    /// One of the player's keys, `[user]`'s or a named set's.
    fn user(&mut self, key: &str, value: &toml::Value) {
        let (Some(spelled), Some(bound)) = (Spelled::of(key), Bound::of(value)) else {
            self.said.push(format!(
                "{key}: not a key and what it does, as Vellum writes them"
            ));
            return;
        };
        if bound.shipped(&spelled) {
            self.defaults += 1;
            return;
        }
        let made = spelled.chord().and_then(|chord| {
            if let Some(why) = chord.refused() {
                return Err(why);
            }
            Ok(bound.does()?.map(|does| (chord, does)))
        });
        match made {
            Ok(Some((chord, does))) => self.keys.push(Imported {
                set: 0,
                chord,
                does,
            }),
            Ok(None) => {}
            Err(why) => self.said.push(format!("{key}: {why}")),
        }
    }

    /// One of `[app]`'s, an action and its key, which Vellum keeps above the
    /// player's: Find's three are brought.
    fn app(&mut self, action: &str, key: &toml::Value) {
        let Some(spelled) = key.as_str().and_then(Spelled::of) else {
            return;
        };
        let shipped = DEFAULT_APP.iter().any(|(name, written)| {
            *name == action && Spelled::of(written).as_ref() == Some(&spelled)
        });
        if shipped {
            self.defaults += 1;
            return;
        }
        let shown = key.as_str().unwrap_or_default();
        let does = match action {
            "start_search" => Action::Find,
            "next_search_match" => Action::FindNext,
            "prev_search_match" => Action::FindPrevious,
            _ => {
                self.said.push(format!(
                    "{shown} ([app] {action}): Hydra has no key action for {action}"
                ));
                return;
            }
        };
        match spelled.chord() {
            Ok(chord) => self.keys.push(Imported {
                set: 0,
                chord,
                does: Macro::Act(does),
            }),
            Err(why) => self.said.push(format!("{shown} ([app] {action}): {why}")),
        }
    }

    /// `[menu]`, the keys of Vellum's menus: those the player changed, said.
    fn menu(&mut self, menu: &toml::Table) {
        let changed: Vec<&str> = DEFAULT_MENU
            .iter()
            .filter(|(action, written)| {
                menu.get(*action)
                    .and_then(toml::Value::as_str)
                    .is_some_and(|key| Spelled::of(key) != Spelled::of(written))
            })
            .map(|(action, _)| *action)
            .collect();
        if !changed.is_empty() {
            self.said.push(format!(
                "[menu] {}: the keys of Vellum's menus; Hydra's menus take their own keys",
                changed.join(", ")
            ));
        }
    }
}

#[cfg(test)]
mod tests;
