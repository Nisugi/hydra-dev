//! How the controller feels: `[controller_tuning]` in the controller file.
//! Every field is optional, and one not written is Hydra's.
//!
//! ```toml
//! [controller_tuning]
//! movement_stick = "left"    # the stick that walks: left or right
//! opposing_stick = "scroll"  # the other, while no wheel is open: scroll or none
//! back_slice = "down"        # where Back sits in a wheel's folder, or none
//! deadzone = 50              # % a stick is pushed before a slice is aimed
//! aim_dwell_ms = 150         # held on a leaf this long, it is committed
//! nav_dwell_ms = 150         # held on a folder or Back, the wheel goes in or out
//! fire_debounce_ms = 300     # a fire this soon after the last is not sent
//! release_grace_ms = 40      # the walking stick stilled this long after a wheel closes
//! fire_mode = "release"      # how a leaf fires: release, edge or retract
//! edge_threshold = 90        # % out an edge leaf fires
//! retract_delta = 10         # % back from its furthest a retract leaf fires
//! trigger_open_pct = 60      # % an analog trigger is pulled to open its wheel
//! trigger_close_pct = 40     # % it falls under to let go
//! wheel_min_open_ms = 150    # a wheel stays open at least this long
//! ```

use super::wheel::{FireMode, Timing};

/// The controller's feel.
#[derive(Clone, Debug, PartialEq)]
pub struct Tuning {
    /// The right stick walks, and the left aims and scrolls.
    pub walk_right: bool,
    /// The stick that does not walk scrolls the window in use, or steps
    /// through interact mode.
    pub other_scrolls: bool,
    /// Where Back sits in a folder: `down`, `up-left` and the rest, or
    /// `none`.
    pub back_slice: String,
    /// How far a stick is pushed, in percent, before a slice is aimed.
    pub deadzone: u8,
    /// Held on a leaf this long, in milliseconds, it is committed.
    pub aim_dwell_ms: u32,
    /// Held on a folder or Back this long, in milliseconds, the wheel goes
    /// in or out.
    pub nav_dwell_ms: u32,
    /// A fire this soon after the last, in milliseconds, is not sent.
    pub fire_debounce_ms: u32,
    /// The walking stick is stilled this long, in milliseconds, after a
    /// wheel closes.
    pub release_grace_ms: u32,
    /// How a leaf fires, for a slice that does not say.
    pub fire_mode: FireMode,
    /// How far out, in percent, an edge leaf fires.
    pub edge_threshold: u8,
    /// How far back from its furthest, in percent, a retract leaf fires.
    pub retract_delta: u8,
    /// How far an analog trigger is pulled, in percent, to open its wheel.
    pub trigger_open_pct: u8,
    /// How far an analog trigger falls under, in percent, to let its wheel go.
    pub trigger_close_pct: u8,
    /// A wheel stays open at least this long, in milliseconds.
    pub wheel_min_open_ms: u32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            walk_right: false,
            other_scrolls: true,
            back_slice: "down".to_owned(),
            deadzone: 50,
            aim_dwell_ms: 150,
            nav_dwell_ms: 150,
            fire_debounce_ms: 300,
            release_grace_ms: 40,
            fire_mode: FireMode::Release,
            edge_threshold: 90,
            retract_delta: 10,
            trigger_open_pct: 60,
            trigger_close_pct: 40,
            wheel_min_open_ms: 150,
        }
    }
}

impl Tuning {
    /// What `[controller_tuning]` in `table` says, over Hydra's.
    pub fn read(table: &toml::Table) -> Self {
        let mut tuning = Self::default();
        let Some(written) = table
            .get("controller_tuning")
            .and_then(toml::Value::as_table)
        else {
            return tuning;
        };
        let said = |key: &str| written.get(key).and_then(toml::Value::as_str);
        let number = |key: &str| written.get(key).and_then(toml::Value::as_integer);
        let percent = |key: &str, into: &mut u8| {
            if let Some(read) = number(key).and_then(|read| u8::try_from(read.clamp(0, 100)).ok()) {
                *into = read;
            }
        };
        let millis = |key: &str, into: &mut u32| {
            if let Some(read) = number(key).and_then(|read| u32::try_from(read.max(0)).ok()) {
                *into = read;
            }
        };
        if let Some(stick) = said("movement_stick") {
            tuning.walk_right = stick.eq_ignore_ascii_case("right");
        }
        if let Some(other) = said("opposing_stick") {
            tuning.other_scrolls = !other.eq_ignore_ascii_case("none");
        }
        if let Some(side) = said("back_slice") {
            side.trim()
                .to_lowercase()
                .clone_into(&mut tuning.back_slice);
        }
        if let Some(mode) = said("fire_mode") {
            tuning.fire_mode = FireMode::named(mode.trim());
        }
        percent("deadzone", &mut tuning.deadzone);
        percent("edge_threshold", &mut tuning.edge_threshold);
        percent("retract_delta", &mut tuning.retract_delta);
        percent("trigger_open_pct", &mut tuning.trigger_open_pct);
        percent("trigger_close_pct", &mut tuning.trigger_close_pct);
        millis("aim_dwell_ms", &mut tuning.aim_dwell_ms);
        millis("nav_dwell_ms", &mut tuning.nav_dwell_ms);
        millis("fire_debounce_ms", &mut tuning.fire_debounce_ms);
        millis("release_grace_ms", &mut tuning.release_grace_ms);
        millis("wheel_min_open_ms", &mut tuning.wheel_min_open_ms);
        tuning
    }

    /// The feel the wheel is aimed with.
    #[must_use]
    pub fn timing(&self) -> Timing {
        Timing {
            deadzone: (f32::from(self.deadzone) / 100.0).min(0.99),
            aim_ms: u128::from(self.aim_dwell_ms),
            nav_ms: u128::from(self.nav_dwell_ms),
            fire_mode: self.fire_mode,
            edge_threshold: f32::from(self.edge_threshold) / 100.0,
            retract_delta: f32::from(self.retract_delta) / 100.0,
        }
    }

    /// How far, 0 to 1, an analog trigger opens its wheel, and falls under
    /// to let go: the second always under the first.
    #[must_use]
    pub fn trigger(&self) -> (f32, f32) {
        let open = (f32::from(self.trigger_open_pct) / 100.0).clamp(0.05, 1.0);
        let close = (f32::from(self.trigger_close_pct) / 100.0).clamp(0.0, open - 0.01);
        (open, close)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tuning_written_is_over_hydras() {
        let read = |text: &str| Tuning::read(&text.parse().expect("toml"));
        assert_eq!(read(""), Tuning::default());
        let tuning = read(
            "[controller_tuning]\nmovement_stick = \"right\"\nopposing_stick = \"none\"\n\
             back_slice = \"Up-Left\"\ndeadzone = 300\nfire_mode = \"edge\"\naim_dwell_ms = -5\n\
             trigger_open_pct = 30\ntrigger_close_pct = 50\n",
        );
        assert!(tuning.walk_right && !tuning.other_scrolls);
        assert_eq!(tuning.back_slice, "up-left");
        assert_eq!(tuning.deadzone, 100, "a percent at most");
        assert_eq!(tuning.fire_mode, FireMode::Edge);
        assert_eq!(tuning.aim_dwell_ms, 0);
        let (open, close) = tuning.trigger();
        assert!(
            (open - 0.3).abs() < 1e-6 && close < open,
            "close under open"
        );
        assert!((tuning.timing().deadzone - 0.99).abs() < 1e-6);
    }
}
