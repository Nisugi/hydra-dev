//! How the controller feels: `[controller_tuning]` in the controller file.
//! Every field is optional, and one not written is Hydra's.
//!
//! ```toml
//! [controller_tuning]
//! movement_stick = "left"    # the stick that walks: left or right
//! opposing_stick = "scroll"  # the other, while no wheel is open: scroll or none
//! ```

/// The controller's feel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tuning {
    /// The right stick walks, and the left aims and scrolls.
    pub(crate) walk_right: bool,
    /// The stick that does not walk scrolls the window in use, or steps
    /// through interact mode.
    pub(crate) other_scrolls: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            walk_right: false,
            other_scrolls: true,
        }
    }
}

impl Tuning {
    /// What `[controller_tuning]` in `table` says, over Hydra's.
    pub(crate) fn read(table: &toml::Table) -> Self {
        let mut tuning = Self::default();
        let Some(written) = table
            .get("controller_tuning")
            .and_then(toml::Value::as_table)
        else {
            return tuning;
        };
        let said = |key: &str| written.get(key).and_then(toml::Value::as_str);
        if let Some(stick) = said("movement_stick") {
            tuning.walk_right = stick.eq_ignore_ascii_case("right");
        }
        if let Some(other) = said("opposing_stick") {
            tuning.other_scrolls = !other.eq_ignore_ascii_case("none");
        }
        tuning
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tuning_written_is_over_hydras() {
        let read = |text: &str| Tuning::read(&text.parse().expect("toml"));
        assert_eq!(read(""), Tuning::default());
        assert_eq!(
            read("[controller_tuning]\nmovement_stick = \"right\"\nopposing_stick = \"none\"\n"),
            Tuning {
                walk_right: true,
                other_scrolls: false
            }
        );
    }
}
