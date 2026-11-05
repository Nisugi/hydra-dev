//! The character's enhancive settings: how often the list is asked for
//! while the benefits are on, and the two thresholds an item is warned
//! under. Kept in the settings file's `enhancives` section; each unset
//! means its default.

use serde::{Deserialize, Serialize};

/// The section's name in the settings file.
pub const SECTION: &str = "enhancives";

/// How many minutes between asks unless chosen.
pub const INTERVAL_MINUTES: u32 = 5;
/// The charges an item is warned at or under unless chosen.
pub const CHARGE_THRESHOLD: u32 = 5;
/// The days to a charged-until time an item is warned within unless chosen.
pub const DAYS_THRESHOLD: u32 = 7;

/// The General page's key for the interval.
pub const INTERVAL_KEY: &str = "enhancive_interval";
/// The General page's key for the charge threshold.
pub const CHARGES_KEY: &str = "enhancive_charges";
/// The General page's key for the days threshold.
pub const DAYS_KEY: &str = "enhancive_days";

/// The `enhancives` section.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Minutes between asks while the benefits are on; 0, never asked on
    /// an interval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_minutes: Option<u32>,
    /// Charges an item is warned at or under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charge_threshold: Option<u32>,
    /// Days to a charged-until time an item is warned within.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days_threshold: Option<u32>,
}

impl Settings {
    /// Minutes between asks: the setting, or [`INTERVAL_MINUTES`].
    #[must_use]
    pub fn interval_minutes(&self) -> u32 {
        self.interval_minutes.unwrap_or(INTERVAL_MINUTES)
    }

    /// The charge threshold: the setting, or [`CHARGE_THRESHOLD`].
    #[must_use]
    pub fn charge_threshold(&self) -> u32 {
        self.charge_threshold.unwrap_or(CHARGE_THRESHOLD)
    }

    /// The days threshold: the setting, or [`DAYS_THRESHOLD`].
    #[must_use]
    pub fn days_threshold(&self) -> u32 {
        self.days_threshold.unwrap_or(DAYS_THRESHOLD)
    }

    /// The page's `key` set to `to`, or back to its default with none:
    /// what was done.
    ///
    /// # Errors
    ///
    /// A key that is not one of the three, or a value that is not a whole
    /// number in its range.
    pub fn set(&mut self, key: &str, to: Option<&str>) -> Result<String, String> {
        let (slot, most, what, default) = match key {
            INTERVAL_KEY => (
                &mut self.interval_minutes,
                1440,
                "minutes between asks",
                INTERVAL_MINUTES,
            ),
            CHARGES_KEY => (
                &mut self.charge_threshold,
                10_000,
                "charges warned at",
                CHARGE_THRESHOLD,
            ),
            DAYS_KEY => (
                &mut self.days_threshold,
                3650,
                "days warned within",
                DAYS_THRESHOLD,
            ),
            _ => return Err(format!("No enhancive setting {key}.")),
        };
        *slot = match to.map(str::trim).filter(|to| !to.is_empty()) {
            None => None,
            Some(to) => Some(
                to.parse::<u32>()
                    .ok()
                    .filter(|n| *n <= most)
                    .ok_or_else(|| format!("`{to}` is not a whole number, 0 to {most}."))?,
            ),
        };
        Ok(match *slot {
            Some(0) if key == INTERVAL_KEY => {
                "The enhancive list is never asked for on an interval.".to_owned()
            }
            Some(n) => format!("Enhancives: {what} is {n}."),
            None => format!("Enhancives: {what} is {default}, its default."),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_setting_has_its_default_and_is_checked() {
        let mut settings = Settings::default();
        assert_eq!(settings.interval_minutes(), 5);
        assert_eq!(settings.charge_threshold(), 5);
        assert_eq!(settings.days_threshold(), 7);
        assert_eq!(
            settings.set(INTERVAL_KEY, Some("10")),
            Ok("Enhancives: minutes between asks is 10.".to_owned())
        );
        assert_eq!(settings.interval_minutes(), 10);
        assert!(settings.set(INTERVAL_KEY, Some("soon")).is_err());
        assert!(settings.set(DAYS_KEY, Some("4000")).is_err());
        settings
            .set(CHARGES_KEY, Some("3"))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(settings.charge_threshold(), 3);
        settings
            .set(CHARGES_KEY, None)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(settings.charge_threshold(), 5);
        assert!(settings.set("enhancive_colour", Some("1")).is_err());
        settings
            .set(INTERVAL_KEY, None)
            .unwrap_or_else(|e| panic!("{e}"));
        let written = serde_json::to_string(&settings).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(written, "{}");
    }
}
