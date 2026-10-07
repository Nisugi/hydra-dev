//! The play window's title bar: Hydra's own in place of the system's, when
//! the player asks, with what it shows chosen on its page.
//!
//! With its own title bar the window has no system frame: the top bar is
//! the title bar, dragged to move the window and double-clicked to
//! maximize it, with the minimize, maximize and close buttons at its right
//! end, and the window's edges dragged to resize it. The left side shows
//! the parts the player listed, in that order: the character, how it is
//! connected, the room's title, the room's number. The right side shows
//! the buttons the player listed, in that order, before the window's.

use hydra_ui::settings::{Page, Row, RowKind, Value};
use serde::{Deserialize, Serialize};

/// The page's id, among the widgets' pages.
pub(crate) const PAGE: &str = "titlebar";

/// A part of the left side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Part {
    /// The character's name.
    Character,
    /// How it is connected.
    Connection,
    /// The room's title.
    Room,
    /// The game's number for the room.
    Number,
}

impl Part {
    const ALL: [Part; 4] = [Part::Character, Part::Connection, Part::Room, Part::Number];

    const fn word(self) -> &'static str {
        match self {
            Part::Character => "character",
            Part::Connection => "connection",
            Part::Room => "room",
            Part::Number => "number",
        }
    }
}

/// A button of the right side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Button {
    Lock,
    Arrange,
    Drawers,
    Layout,
    Keys,
    Log,
    Settings,
}

impl Button {
    const ALL: [Button; 7] = [
        Button::Lock,
        Button::Arrange,
        Button::Drawers,
        Button::Layout,
        Button::Keys,
        Button::Log,
        Button::Settings,
    ];

    const fn word(self) -> &'static str {
        match self {
            Button::Lock => "lock",
            Button::Arrange => "arrange",
            Button::Drawers => "drawers",
            Button::Layout => "layout",
            Button::Keys => "keys",
            Button::Log => "log",
            Button::Settings => "settings",
        }
    }
}

/// What the title bar shows, kept with the layout.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TitleBar {
    /// Hydra's own title bar in place of the system's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) own: bool,
    /// The left side, in order.
    #[serde(default = "every_part")]
    pub(crate) parts: Vec<Part>,
    /// The right side's buttons, in order, before the window's own.
    #[serde(default = "every_button")]
    pub(crate) buttons: Vec<Button>,
}

/// The system's title bar shows the room already, so the top bar begins
/// with the character and its connection alone; Hydra's own title bar
/// takes every part when it is switched on.
fn every_part() -> Vec<Part> {
    vec![Part::Character, Part::Connection]
}

fn every_button() -> Vec<Button> {
    Button::ALL.to_vec()
}

impl Default for TitleBar {
    fn default() -> Self {
        Self {
            own: false,
            parts: every_part(),
            buttons: every_button(),
        }
    }
}

const OWN: &str = "own";
const PARTS: &str = "parts";
const BUTTONS: &str = "buttons";

/// The words of `items`, spaced.
fn listed<T: Copy>(items: &[T], word: impl Fn(T) -> &'static str) -> String {
    items
        .iter()
        .map(|item| word(*item))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `written`, words from `all` in any order, each at most once.
fn words<T: Copy + PartialEq>(
    written: &str,
    all: &[T],
    word: impl Fn(T) -> &'static str,
) -> Result<Vec<T>, String> {
    let mut chosen = Vec::new();
    for said in written.split([' ', ',']).filter(|said| !said.is_empty()) {
        let found = all
            .iter()
            .copied()
            .find(|item| word(*item).eq_ignore_ascii_case(said))
            .ok_or_else(|| {
                format!(
                    "`{said}` is not one of {}.",
                    all.iter()
                        .map(|item| word(*item))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?;
        if !chosen.contains(&found) {
            chosen.push(found);
        }
    }
    Ok(chosen)
}

impl TitleBar {
    /// Its page.
    pub(crate) fn page(&self, file: String) -> Page {
        let default = TitleBar::default();
        Page {
            id: PAGE.to_owned(),
            title: "Title bar".to_owned(),
            file,
            takes: "at once".to_owned(),
            problem: None,
            rows: vec![
                Row {
                    key: OWN.to_owned(),
                    label: "Hydra's own title bar".to_owned(),
                    help: "The top bar in place of the system's title bar: drag it to move the \
                           window, double-click it to maximize, with the window's buttons at \
                           its right end; the window's edges resize it."
                        .to_owned(),
                    kind: RowKind::Toggle,
                    value: Value::On(self.own),
                    here: self.own,
                    from: None,
                },
                Row {
                    key: PARTS.to_owned(),
                    label: "Left side".to_owned(),
                    help: "What the left side shows, in order, from: character, connection, \
                           room, number. Leave one out to hide it."
                        .to_owned(),
                    kind: RowKind::Words,
                    value: Value::Text(listed(&self.parts, Part::word)),
                    here: self.parts != default.parts,
                    from: None,
                },
                Row {
                    key: BUTTONS.to_owned(),
                    label: "Buttons".to_owned(),
                    help: "The right side's buttons, in order, from: lock, arrange, drawers, \
                           layout, keys, log, settings. Leave one out to hide it."
                        .to_owned(),
                    kind: RowKind::Words,
                    value: Value::Text(listed(&self.buttons, Button::word)),
                    here: self.buttons != default.buttons,
                    from: None,
                },
            ],
        }
    }

    /// Set `key` to `to`, or back to its own. What was done.
    pub(crate) fn set(&mut self, key: &str, to: Option<&str>) -> Result<String, String> {
        let default = TitleBar::default();
        Ok(match key {
            OWN => {
                self.own = match to.map(str::trim) {
                    None | Some("off") => false,
                    Some("on") => true,
                    Some(other) => return Err(format!("`{other}` is not on or off.")),
                };
                if self.own {
                    // Its own bar is the window's title now: the room and
                    // its number join the character, unless the player
                    // chose the parts already.
                    if self.parts == default.parts {
                        self.parts = Part::ALL.to_vec();
                    }
                    "The window wears Hydra's own title bar.".to_owned()
                } else {
                    "The window wears the system's title bar.".to_owned()
                }
            }
            PARTS => {
                self.parts = match to {
                    None => default.parts,
                    Some(written) => words(written, &Part::ALL, Part::word)?,
                };
                format!("Title bar: {}.", listed(&self.parts, Part::word))
            }
            BUTTONS => {
                self.buttons = match to {
                    None => default.buttons,
                    Some(written) => words(written, &Button::ALL, Button::word)?,
                };
                format!(
                    "Title bar buttons: {}.",
                    listed(&self.buttons, Button::word)
                )
            }
            other => return Err(format!("The title bar has no setting {other}.")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sides_are_words_in_order() {
        let mut bar = TitleBar::default();
        bar.set("parts", Some("room number character"))
            .expect("set");
        assert_eq!(bar.parts, [Part::Room, Part::Number, Part::Character]);
        bar.set("buttons", Some("settings, lock")).expect("set");
        assert_eq!(bar.buttons, [Button::Settings, Button::Lock]);
        assert!(bar.set("parts", Some("weather")).is_err());
        bar.set("parts", None).expect("back");
        assert_eq!(bar.parts, [Part::Character, Part::Connection]);
        bar.set("own", Some("on")).expect("on");
        assert!(bar.own);
        assert_eq!(bar.parts, Part::ALL, "its own bar names the room too");
        let page = bar.page(String::new());
        assert_eq!(page.rows[0].value, Value::On(true));
        assert_eq!(page.rows[2].value, Value::Text("settings lock".to_owned()));
        assert!(page.rows[2].here && page.rows[1].here);
        bar.set("parts", Some("room")).expect("set");
        bar.set("own", Some("off")).expect("off");
        bar.set("own", Some("on")).expect("on again");
        assert_eq!(bar.parts, [Part::Room], "a choice made is kept");
    }

    /// A layout kept before the title bar had a page reads with the bar
    /// as it was: the system's, every part and button.
    #[test]
    fn an_old_file_reads_as_the_default() {
        let bar: TitleBar = serde_json::from_str("{}").expect("read");
        assert_eq!(bar, TitleBar::default());
    }
}
