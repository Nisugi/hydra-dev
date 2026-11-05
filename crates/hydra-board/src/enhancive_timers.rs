//! The Enhancive timers widget's look: each time-charged enhancive item as
//! a bar counting down to its charged-until time, full and in the theme's
//! colour until the end is near, then draining and in a warning colour, so
//! a half-hour potion reads at a glance while a year's sits quiet. Three
//! choices on the widget's page: how near the end the colour turns, how
//! far off an item is left out, and the warning colour.

use serde::{Deserialize, Serialize};

/// A colour as red, green and blue, each 0 to 255.
pub type Rgb = [u8; 3];

/// Minutes before the end the bar turns, unless chosen.
pub const WARN_WITHIN_MINUTES: u32 = 10;

/// The page's key for how near the end the bar turns.
pub const WARN_WITHIN: &str = "warn_within";
/// The page's key for how far off an item is left out.
pub const HIDE_BEYOND: &str = "hide_beyond";
/// The page's key for the warning colour.
pub const COLOR: &str = "color";

/// The widget's look, as chosen on its page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnhanciveTimersLook {
    /// Minutes before the end the bar drains and turns; unset,
    /// [`WARN_WITHIN_MINUTES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warn_within_minutes: Option<u32>,
    /// Hours: an item charged until further off than this is left out;
    /// unset or 0, every item shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_beyond_hours: Option<u32>,
    /// The warning colour; unset, the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
}

/// Each row of the page: its key, what a player calls it, and a line of
/// what it is.
pub const ROWS: [(&str, &str, &str); 3] = [
    (
        WARN_WITHIN,
        "Turns within",
        "Minutes before an item's charged-until time its bar drains and turns the warning colour; 10 unless chosen.",
    ),
    (
        HIDE_BEYOND,
        "Leave out beyond",
        "Hours: an item charged until further off than this is not shown, so a year's potion sits out of the way; 0 shows every item.",
    ),
    (
        COLOR,
        "Warning colour",
        "The bar's fill once the end is near; empty, the theme's warning colour.",
    ),
];

impl EnhanciveTimersLook {
    /// Seconds before the end the bar turns.
    #[must_use]
    pub fn warn_within(&self) -> i64 {
        i64::from(self.warn_within_minutes.unwrap_or(WARN_WITHIN_MINUTES)) * 60
    }

    /// Seconds beyond which an item is left out; none, every item shows.
    #[must_use]
    pub fn hide_beyond(&self) -> Option<i64> {
        self.hide_beyond_hours
            .filter(|hours| *hours > 0)
            .map(|hours| i64::from(hours) * 3600)
    }

    /// The row `key` names set to `to` as written on the page, or back to
    /// its own with none.
    ///
    /// # Errors
    ///
    /// A key that names no row, or a value that is not what the row takes.
    pub fn set(
        &mut self,
        key: &str,
        to: Option<&str>,
        rgb: impl Fn(&str) -> Option<Rgb>,
    ) -> Result<(), String> {
        let to = to.map(str::trim).filter(|to| !to.is_empty());
        match key {
            WARN_WITHIN | HIDE_BEYOND => {
                let (slot, most) = if key == WARN_WITHIN {
                    (&mut self.warn_within_minutes, 1440)
                } else {
                    (&mut self.hide_beyond_hours, 24 * 400)
                };
                *slot = match to {
                    None => None,
                    Some(to) => Some(
                        to.parse::<u32>()
                            .ok()
                            .filter(|n| *n <= most)
                            .ok_or_else(|| format!("`{to}` is not a whole number, 0 to {most}."))?,
                    ),
                };
            }
            COLOR => {
                self.color = match to {
                    None => None,
                    Some(to) => Some(rgb(to).ok_or_else(|| format!("`{to}` is not a colour."))?),
                };
            }
            _ => return Err(format!("The Enhancive timers widget has no row {key}.")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_is_set_and_put_back_and_the_default_writes_nothing() {
        let mut look = EnhanciveTimersLook::default();
        let rgb = |text: &str| (text == "#ff0000").then_some([255, 0, 0]);
        assert_eq!(look.warn_within(), 600);
        assert_eq!(look.hide_beyond(), None);
        look.set(WARN_WITHIN, Some("5"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(look.warn_within(), 300);
        look.set(HIDE_BEYOND, Some("48"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(look.hide_beyond(), Some(48 * 3600));
        look.set(HIDE_BEYOND, Some("0"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(look.hide_beyond(), None, "0 shows every item");
        assert!(look.set(WARN_WITHIN, Some("soon"), rgb).is_err());
        look.set(COLOR, Some("#ff0000"), rgb)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(look.color, Some([255, 0, 0]));
        assert!(look.set(COLOR, Some("reddish"), rgb).is_err());
        assert!(look.set("size", Some("1"), rgb).is_err());
        for (key, _, _) in ROWS {
            look.set(key, None, rgb).unwrap_or_else(|e| panic!("{e}"));
        }
        let written = serde_json::to_string(&look).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(written, "{}");
    }
}
