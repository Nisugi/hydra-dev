//! What a key does: a **macro** is a keybind that sends one or more
//! commands to the game, fills the command input, or performs one of
//! Hydra's actions.
//!
//! A send macro's text is cut into commands at each `\r`, each piece one
//! command, empty pieces dropped, and a piece that is `s` and a number of
//! seconds (`s1.5`) a wait before the rest. Each command is one line, as
//! every key's must be (`hydra_ui::validate_line`). A trailing `\r` means
//! nothing: a macro's kind, not its last character, says whether it is
//! sent.

use std::time::Duration;

/// The longest a wait in a macro may be, so a slip of the finger (`s600`)
/// does not hold a character's commands for ten minutes.
pub(crate) const LONGEST_WAIT: Duration = Duration::from_mins(1);

/// What a key does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Macro {
    /// Send these commands to the game, as if typed: `\r` between two, and
    /// `s1.5` for a wait.
    Send(String),
    /// Put this in the command input, not sent.
    Fill(String),
    /// Perform one of Hydra's actions.
    Act(Action),
    /// Press a hotbar's button, by the bar's name and the button's id or
    /// nickname: a button's own hotkey, or a controller's bind.
    Hotbar { bar: String, button: String },
}

/// One of Hydra's actions a key performs. None is named before it does
/// something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// Use this macro set, 1 to 9, over set 0; set 0 alone for 0. Kept for
    /// the character.
    Set(u8),
    /// Send what is typed; on an empty line, the last command again
    /// (Wrayth's `{ReturnOrRepeatLast}`).
    SendOrRepeat,
    /// Send the last command typed again.
    RepeatLast,
    /// Send the command typed before the last again.
    RepeatSecondLast,
    /// Back a command through what was typed, into the input.
    HistoryBack,
    /// Forward a command through what was typed.
    HistoryForward,
    /// Empty the command input.
    ClearInput,
    /// Scroll the window in use back a page.
    ScrollPageUp,
    /// Forward a page.
    ScrollPageDown,
    /// Back a line.
    ScrollLineUp,
    /// Forward a line.
    ScrollLineDown,
    /// To its oldest line.
    ScrollTop,
    /// To its newest line.
    ScrollBottom,
    /// Make the next window the one in use.
    NextWindow,
    /// The window before.
    PreviousWindow,
    /// Show the next tab of the window in use's stack.
    NextTab,
    /// The tab before.
    PreviousTab,
    /// Show the first tab, anywhere in the play window, with lines unread.
    NextUnreadTab,
    /// Open the Find bar over the window in use.
    Find,
    /// Go to the line found before.
    FindNext,
    /// Go to the line found after.
    FindPrevious,
    /// Target the next creature the game lists as one to attack, round.
    TargetNext,
    /// The one before.
    TargetPrevious,
    /// Target nothing: `target clear`.
    TargetClear,
    /// Open the top drawer, or shut it.
    DrawerTop,
    /// The bottom drawer.
    DrawerBottom,
    /// The left drawer.
    DrawerLeft,
    /// The right drawer.
    DrawerRight,
    /// The top bar's Lock: every window kept where it is, or free again.
    Lock,
    /// The top bar's Arrange.
    Arrange,
    /// The play window of the hub's first to ninth character, 1 to 9: open,
    /// and with the keyboard.
    Character(u8),
}

/// Each character's action's name in the keybinds file, 1 to 9.
const CHARACTER_NAMES: [&str; 9] = [
    "character_1",
    "character_2",
    "character_3",
    "character_4",
    "character_5",
    "character_6",
    "character_7",
    "character_8",
    "character_9",
];

/// Each character's action's name for a player.
const CHARACTER_LABELS: [&str; 9] = [
    "The first character's window",
    "The second character's window",
    "The third character's window",
    "The fourth character's window",
    "The fifth character's window",
    "The sixth character's window",
    "The seventh character's window",
    "The eighth character's window",
    "The ninth character's window",
];

/// Each set's action's name in the keybinds file.
const SET_NAMES: [&str; 10] = [
    "macro_set_0",
    "macro_set_1",
    "macro_set_2",
    "macro_set_3",
    "macro_set_4",
    "macro_set_5",
    "macro_set_6",
    "macro_set_7",
    "macro_set_8",
    "macro_set_9",
];

/// Each set's action's name for a player.
const SET_LABELS: [&str; 10] = [
    "Use set 0 alone",
    "Use macro set 1",
    "Use macro set 2",
    "Use macro set 3",
    "Use macro set 4",
    "Use macro set 5",
    "Use macro set 6",
    "Use macro set 7",
    "Use macro set 8",
    "Use macro set 9",
];

impl Action {
    /// Every action, in the order the Keys page lists them.
    pub const ALL: [Self; 48] = [
        Self::SendOrRepeat,
        Self::RepeatLast,
        Self::RepeatSecondLast,
        Self::HistoryBack,
        Self::HistoryForward,
        Self::ClearInput,
        Self::ScrollPageUp,
        Self::ScrollPageDown,
        Self::ScrollLineUp,
        Self::ScrollLineDown,
        Self::ScrollTop,
        Self::ScrollBottom,
        Self::NextWindow,
        Self::PreviousWindow,
        Self::NextTab,
        Self::PreviousTab,
        Self::NextUnreadTab,
        Self::Find,
        Self::FindNext,
        Self::FindPrevious,
        Self::TargetNext,
        Self::TargetPrevious,
        Self::TargetClear,
        Self::DrawerTop,
        Self::DrawerBottom,
        Self::DrawerLeft,
        Self::DrawerRight,
        Self::Lock,
        Self::Arrange,
        Self::Character(1),
        Self::Character(2),
        Self::Character(3),
        Self::Character(4),
        Self::Character(5),
        Self::Character(6),
        Self::Character(7),
        Self::Character(8),
        Self::Character(9),
        Self::Set(0),
        Self::Set(1),
        Self::Set(2),
        Self::Set(3),
        Self::Set(4),
        Self::Set(5),
        Self::Set(6),
        Self::Set(7),
        Self::Set(8),
        Self::Set(9),
    ];

    /// Its name in the keybinds file.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Set(set) => SET_NAMES[usize::from(set.min(9))],
            Self::SendOrRepeat => "send_or_repeat",
            Self::RepeatLast => "repeat_last",
            Self::RepeatSecondLast => "repeat_second_last",
            Self::HistoryBack => "history_back",
            Self::HistoryForward => "history_forward",
            Self::ClearInput => "clear_input",
            Self::ScrollPageUp => "scroll_page_up",
            Self::ScrollPageDown => "scroll_page_down",
            Self::ScrollLineUp => "scroll_line_up",
            Self::ScrollLineDown => "scroll_line_down",
            Self::ScrollTop => "scroll_top",
            Self::ScrollBottom => "scroll_bottom",
            Self::NextWindow => "next_window",
            Self::PreviousWindow => "previous_window",
            Self::NextTab => "next_tab",
            Self::PreviousTab => "previous_tab",
            Self::NextUnreadTab => "next_unread_tab",
            Self::Find => "find",
            Self::FindNext => "find_next",
            Self::FindPrevious => "find_previous",
            Self::TargetNext => "target_next",
            Self::TargetPrevious => "target_previous",
            Self::TargetClear => "target_clear",
            Self::DrawerTop => "drawer_top",
            Self::DrawerBottom => "drawer_bottom",
            Self::DrawerLeft => "drawer_left",
            Self::DrawerRight => "drawer_right",
            Self::Lock => "lock",
            Self::Arrange => "arrange",
            Self::Character(n) => CHARACTER_NAMES[usize::from(n.clamp(1, 9) - 1)],
        }
    }

    /// Its name for a player.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Set(set) => SET_LABELS[usize::from(set.min(9))],
            Self::SendOrRepeat => "Send, or on an empty line repeat",
            Self::RepeatLast => "Repeat the last command",
            Self::RepeatSecondLast => "Repeat the one before it",
            Self::HistoryBack => "Back through what was typed",
            Self::HistoryForward => "Forward through what was typed",
            Self::ClearInput => "Clear the command input",
            Self::ScrollPageUp => "Scroll back a page",
            Self::ScrollPageDown => "Scroll forward a page",
            Self::ScrollLineUp => "Scroll back a line",
            Self::ScrollLineDown => "Scroll forward a line",
            Self::ScrollTop => "Scroll to the oldest line",
            Self::ScrollBottom => "Scroll to the newest line",
            Self::NextWindow => "Use the next window",
            Self::PreviousWindow => "Use the window before",
            Self::NextTab => "Show the next tab",
            Self::PreviousTab => "Show the tab before",
            Self::NextUnreadTab => "Show a tab with lines unread",
            Self::Find => "Find in the window in use",
            Self::FindNext => "Find the one before",
            Self::FindPrevious => "Find the one after",
            Self::TargetNext => "Target the next creature",
            Self::TargetPrevious => "Target the creature before",
            Self::TargetClear => "Target nothing",
            Self::DrawerTop => "Open or shut the top drawer",
            Self::DrawerBottom => "Open or shut the bottom drawer",
            Self::DrawerLeft => "Open or shut the left drawer",
            Self::DrawerRight => "Open or shut the right drawer",
            Self::Lock => "Lock the windows, or free them",
            Self::Arrange => "Arrange, or stop",
            Self::Character(n) => CHARACTER_LABELS[usize::from(n.clamp(1, 9) - 1)],
        }
    }

    /// Whether it edits the command input, and so waits for the input to
    /// have the keyboard with nothing open: while something else does, its
    /// key is left to that -- Escape closes a menu, Up moves in a list.
    #[must_use]
    pub fn on_input(self) -> bool {
        matches!(
            self,
            Self::HistoryBack | Self::HistoryForward | Self::ClearInput
        )
    }

    /// The action named `name` in the keybinds file.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|action| action.name().eq_ignore_ascii_case(name.trim()))
    }
}

/// One step of a send macro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// A command sent.
    Line(String),
    /// A wait before the rest.
    Wait(Duration),
}

impl Macro {
    /// A send macro's commands and waits, in order; any other kind, none.
    ///
    /// # Errors
    ///
    /// Why it cannot be sent, in words for the player: a command that is not
    /// one line, a wait too long, or nothing to send.
    pub(crate) fn steps(&self) -> Result<Vec<Step>, String> {
        let Self::Send(text) = self else {
            return Ok(Vec::new());
        };
        let mut steps = Vec::new();
        for piece in text.split(['\r', '\n']).map(str::trim) {
            if piece.is_empty() {
                continue;
            }
            if let Some(wait) = wait(piece) {
                steps.push(Step::Wait(wait?));
                continue;
            }
            hydra_ui::validate_line(piece).map_err(|why| format!("`{piece}`: {why}"))?;
            steps.push(Step::Line(piece.to_owned()));
        }
        if !steps.iter().any(|step| matches!(step, Step::Line(_))) {
            return Err("it sends no command".to_owned());
        }
        Ok(steps)
    }

    /// Whether it can be done as written.
    ///
    /// # Errors
    ///
    /// Why not, in words for the player.
    pub(crate) fn check(&self) -> Result<(), String> {
        match self {
            Self::Send(_) => self.steps().map(|_| ()),
            Self::Fill(text) => hydra_ui::validate_line(text).map_err(|why| why.to_string()),
            Self::Hotbar { bar, button } if bar.trim().is_empty() || button.trim().is_empty() => {
                Err("a hotbar's button is named by its bar and its id".to_owned())
            }
            Self::Act(_) | Self::Hotbar { .. } => Ok(()),
        }
    }

    /// What it does, for a player: that it sends, fills or does what.
    #[must_use]
    pub fn said(&self) -> String {
        match self {
            Self::Send(text) => format!("sends `{}`", shown(text)),
            Self::Fill(text) => format!("fills the input with `{text}`"),
            Self::Act(action) => format!("does {}", action.label()),
            Self::Hotbar { bar, button } => format!("presses {bar}'s {button}"),
        }
    }

    /// It as the keybinds file writes it, a TOML value: a send macro a
    /// string, the others an inline table.
    pub(crate) fn written(&self) -> String {
        let quoted = |text: &str| toml::Value::String(text.to_owned()).to_string();
        match self {
            Self::Send(text) => quoted(text),
            Self::Fill(text) => format!("{{ fill = {} }}", quoted(text)),
            Self::Act(action) => format!("{{ action = {} }}", quoted(action.name())),
            Self::Hotbar { bar, button } => {
                format!(
                    "{{ hotbar = {}, button = {} }}",
                    quoted(bar),
                    quoted(button)
                )
            }
        }
    }

    /// The macro a keybinds file's value is: `Ok(None)` for `""`, which
    /// unbinds a key Hydra binds.
    ///
    /// # Errors
    ///
    /// What is wrong with it, in words for the player.
    pub(crate) fn read(value: &toml::Value) -> Result<Option<Self>, String> {
        let made = match value {
            toml::Value::String(text) if text.trim().is_empty() => return Ok(None),
            toml::Value::String(text) => Self::Send(text.clone()),
            toml::Value::Table(table) if table.len() == 1 => {
                match table
                    .iter()
                    .next()
                    .map(|(kind, value)| (kind.as_str(), value))
                {
                    Some(("fill", toml::Value::String(text))) => Self::Fill(text.clone()),
                    Some(("action", toml::Value::String(name))) => Self::Act(
                        Action::named(name)
                            .ok_or_else(|| format!("`{name}` is not an action Hydra has"))?,
                    ),
                    _ => return Err(KINDS.to_owned()),
                }
            }
            _ => return Err(KINDS.to_owned()),
        };
        made.check()?;
        Ok(Some(made))
    }
}

/// What a keybinds file's value may be.
const KINDS: &str = "a key is bound to \"commands\", { fill = \"text\" } or { action = \"name\" }";

/// A send macro's text as the Keys page shows it and a player types it:
/// each `\r` written as the two characters `\r`.
pub(crate) fn shown(text: &str) -> String {
    text.replace('\r', "\\r")
}

/// Text a player typed on the Keys page, each `\r` they wrote as two
/// characters made the one.
pub(crate) fn typed(text: &str) -> String {
    text.replace("\\r", "\r")
}

/// The wait `piece` is, when it is one: `s` and a number of seconds.
fn wait(piece: &str) -> Option<Result<Duration, String>> {
    let seconds: f32 = piece.strip_prefix(['s', 'S'])?.parse().ok()?;
    let wait = Duration::try_from_secs_f32(seconds)
        .ok()
        .filter(|wait| *wait <= LONGEST_WAIT && !wait.is_zero());
    Some(wait.ok_or_else(|| {
        format!(
            "`{piece}` waits from a moment to {} seconds",
            LONGEST_WAIT.as_secs()
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(steps: &[Step]) -> Vec<String> {
        steps
            .iter()
            .map(|step| match step {
                Step::Line(line) => line.clone(),
                Step::Wait(wait) => format!("wait {}ms", wait.as_millis()),
            })
            .collect()
    }

    /// A send macro is cut at each `\r` (or line end) into commands and
    /// waits, in order, empty pieces dropped.
    #[test]
    fn a_send_macro_is_cut_into_commands_and_waits() {
        let steps = Macro::Send("stance off\r\rprep 118\r s1.5 \rcast\r".to_owned()).steps();
        assert_eq!(
            steps.as_deref().map(lines),
            Ok(vec![
                "stance off".to_owned(),
                "prep 118".to_owned(),
                "wait 1500ms".to_owned(),
                "cast".to_owned()
            ])
        );
        assert_eq!(
            Macro::Send("look\nsearch".to_owned())
                .steps()
                .map(|steps| steps.len()),
            Ok(2)
        );
        assert_eq!(
            Macro::Send("s".to_owned()).steps().as_deref().map(lines),
            Ok(vec!["s".to_owned()]),
            "south is a command, not a wait"
        );
    }

    /// A macro that cannot be sent as written is said, not half sent.
    #[test]
    fn what_cannot_be_sent_is_said() {
        assert!(
            Macro::Send("s1\r  \r".to_owned()).steps().is_err(),
            "no command"
        );
        assert!(
            Macro::Send("look\rs600".to_owned()).steps().is_err(),
            "too long"
        );
        assert!(
            Macro::Send("look\rs0".to_owned()).steps().is_err(),
            "no wait"
        );
        assert!(Macro::Fill("prep 111\rcast".to_owned()).check().is_err());
        assert!(Macro::Fill("prep 111 ".to_owned()).check().is_ok());
    }

    /// Each kind is written as the file reads it back, and `""` unbinds.
    #[test]
    fn each_kind_is_written_as_it_is_read() {
        for made in [
            Macro::Send("stance off\rincant 610".to_owned()),
            Macro::Fill("prep 111 ".to_owned()),
            Macro::Act(Action::Lock),
        ] {
            let text = format!("key = {}", made.written());
            let table: toml::Table = toml::from_str(&text).expect("TOML");
            assert_eq!(Macro::read(&table["key"]), Ok(Some(made)), "{text}");
        }
        assert_eq!(Macro::read(&toml::Value::String(String::new())), Ok(None));
        let set: toml::Table = toml::from_str("key = { action = \"macro_set_3\" }").expect("TOML");
        assert_eq!(
            Macro::read(&set["key"]),
            Ok(Some(Macro::Act(Action::Set(3))))
        );
        let unknown: toml::Table = toml::from_str("key = { action = \"fly\" }").expect("TOML");
        assert!(Macro::read(&unknown["key"]).is_err());
        let two: toml::Table =
            toml::from_str("key = { fill = \"a\", action = \"lock\" }").expect("TOML");
        assert!(Macro::read(&two["key"]).is_err());
    }

    /// Every action's name reads back as the action, and its label is its
    /// own.
    #[test]
    fn every_action_is_named_once() {
        let mut labels = std::collections::HashSet::new();
        for action in Action::ALL {
            assert_eq!(
                Action::named(action.name()),
                Some(action),
                "{}",
                action.name()
            );
            assert!(labels.insert(action.label()), "{}", action.label());
        }
        assert_eq!(Action::named("character_3"), Some(Action::Character(3)));
        assert_eq!(Action::named("macro_set_0"), Some(Action::Set(0)));
    }

    /// The Keys page shows `\r` as the two characters a player types.
    #[test]
    fn a_player_types_a_command_break_as_backslash_r() {
        assert_eq!(shown("a\rb"), "a\\rb");
        assert_eq!(typed("a\\rb"), "a\rb");
    }
}
