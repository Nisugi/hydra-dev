//! A widget's own colours: its words, the ground behind it, and a border
//! round it, each chosen on the widget's page or left to the theme. Kept
//! per placed widget, beside its font, so one Level widget can be red on
//! black and another the theme's.

use serde::{Deserialize, Serialize};

/// A colour as red, green and blue, each 0 to 255.
pub type Rgb = [u8; 3];

/// The page's key for the words' colour.
pub const TEXT: &str = "widget_text_color";
/// The page's key for the ground's colour.
pub const BACKGROUND: &str = "widget_background";
/// The page's key for the border's colour.
pub const BORDER: &str = "widget_border";

/// Each key, what a player calls it, and a line of what it is.
pub const ROWS: [(&str, &str, &str); 3] = [
    (
        TEXT,
        "Text colour",
        "The words this widget draws, where it draws them in the theme's text colour; empty, the theme's.",
    ),
    (
        BACKGROUND,
        "Background",
        "The ground behind this widget, over its window's; empty, none.",
    ),
    (
        BORDER,
        "Border",
        "A line round this widget in this colour; empty, none.",
    ),
];

/// A widget's colours, each set or the theme's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colours {
    /// Its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Rgb>,
    /// The ground behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Rgb>,
    /// A border round it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Rgb>,
}

impl Colours {
    /// The colour the key `key` names.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<Rgb> {
        match key {
            TEXT => self.text,
            BACKGROUND => self.background,
            BORDER => self.border,
            _ => None,
        }
    }

    /// Whether `key` is one of the three.
    #[must_use]
    pub fn has(key: &str) -> bool {
        ROWS.iter().any(|(each, _, _)| *each == key)
    }

    /// The page's `key` set to `to`, or back to the theme's with none.
    /// `rgb` reads a colour as the page writes one.
    ///
    /// # Errors
    ///
    /// A key that is not one of the three, or a value that is not a colour.
    pub fn set(
        &mut self,
        key: &str,
        to: Option<&str>,
        rgb: impl Fn(&str) -> Option<Rgb>,
    ) -> Result<(), String> {
        let colour = match to.map(str::trim).filter(|to| !to.is_empty()) {
            None => None,
            Some(to) => Some(rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?),
        };
        match key {
            TEXT => self.text = colour,
            BACKGROUND => self.background = colour,
            BORDER => self.border = colour,
            _ => return Err(format!("A widget has no colour {key}.")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_colour_is_set_and_put_back_and_nothing_set_writes_nothing() {
        let rgb = |text: &str| (text == "#ff0000").then_some([255, 0, 0]);
        let mut colours = Colours::default();
        for (key, _, _) in ROWS {
            assert!(Colours::has(key));
            colours
                .set(key, Some("#ff0000"), rgb)
                .unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(colours.get(key), Some([255, 0, 0]), "{key}");
            colours
                .set(key, Some(""), rgb)
                .unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(colours.get(key), None, "{key} back");
        }
        assert!(colours.set(TEXT, Some("reddish"), rgb).is_err());
        assert!(
            colours.set("text_color", Some("#ff0000"), rgb).is_err(),
            "a bar's words, not these"
        );
        assert!(!Colours::has("text_color"));
        assert_eq!(serde_json::to_string(&colours).unwrap_or_default(), "{}");
    }
}
