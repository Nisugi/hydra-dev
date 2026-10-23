//! The Aim widget's own: how it looks, and the aim remembered between
//! runs.
//!
//! The game says where the character aims only when the aim changes, so a
//! Hydra just started knows nothing of it. The last aim the game stated is
//! kept beside the character's layout and shown until the game speaks
//! again (`GameState::aim_said`); what it then says replaces it.

use std::path::{Path, PathBuf};

use hydra_ui::settings::{Row, RowKind, Value};
use serde::{Deserialize, Serialize};

/// What the player chose for one Aim widget on its own page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AimLook {
    /// `Aim:` before the part, as the widget first draws it; off, the part
    /// alone.
    #[serde(default = "yes", skip_serializing_if = "std::ops::Not::not")]
    pub(crate) label: bool,
}

const fn yes() -> bool {
    true
}

impl Default for AimLook {
    fn default() -> Self {
        Self { label: true }
    }
}

/// The key of the Aim widget's label row.
const LABEL: &str = "label";

/// The Aim widget's rows: whether its label shows.
pub(crate) fn rows(look: Option<&AimLook>) -> Vec<Row> {
    let label = look.is_none_or(|look| look.label);
    vec![Row {
        key: LABEL.to_owned(),
        label: "Show the Aim label".to_owned(),
        help: "`Aim: right eye`, or `right eye` alone.".to_owned(),
        kind: RowKind::Toggle,
        value: Value::On(label),
        here: !label,
        from: None,
        needs: None,
    }]
}

/// Set the Aim widget's `key` to `to`, or back to its own.
pub(crate) fn set(look: &mut AimLook, key: &str, to: Option<&str>) -> Result<(), String> {
    match key {
        LABEL => {
            look.label = match to.map(str::trim) {
                None | Some("on") => true,
                Some("off") => false,
                Some(other) => return Err(format!("`{other}` is not on or off.")),
            };
            Ok(())
        }
        other => Err(format!("Aim has no setting {other}.")),
    }
}

/// What the Aim widget draws: its look, and the aim to show while the
/// game has not said one this run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AimShown {
    pub(crate) look: AimLook,
    /// The aim remembered from the last run; `None` when none was, or the
    /// character then aimed at nothing.
    pub(crate) remembered: Option<String>,
}

/// The aim kept between runs, in the character's own file beside its
/// layout.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Remembered {
    /// Where the character aimed when the game last said: `right eye`;
    /// `None` for nothing in particular.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) aim: Option<String>,
}

impl Remembered {
    /// Read from `dir`, as `character` on `instance` keeps it; none with
    /// no file, or one that does not read.
    pub(crate) fn load(dir: &Path, instance: Option<&str>, character: &str) -> Self {
        std::fs::read_to_string(file(dir, instance, character))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Write to `dir`, with the next batch of saves.
    pub(crate) fn save(&self, dir: &Path, instance: Option<&str>, character: &str) {
        let Ok(text) = serde_json::to_string_pretty(self) else {
            return;
        };
        crate::store::whole(dir, &file(dir, instance, character), text.into_bytes());
    }

    /// The game has said the aim is `aim`: whether that is news, which
    /// the caller then keeps.
    pub(crate) fn heard(&mut self, aim: Option<&str>) -> bool {
        if self.aim.as_deref() == aim {
            return false;
        }
        self.aim = aim.map(str::to_owned);
        true
    }
}

/// The character's file, beside its layout.
fn file(dir: &Path, instance: Option<&str>, character: &str) -> PathBuf {
    crate::layout::character_file(dir, instance, character).with_extension("aim.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The aim the game last said is written, read back, and replaced
    /// only by news.
    #[test]
    fn the_aim_is_kept_between_runs() {
        let dir = std::env::temp_dir().join(format!("hydra-aim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let mut kept = Remembered::load(&dir, Some("GS3"), "Ashryn");
        assert_eq!(kept.aim, None);
        assert!(kept.heard(Some("right eye")));
        assert!(!kept.heard(Some("right eye")), "no news");
        kept.save(&dir, Some("GS3"), "Ashryn");
        assert_eq!(
            Remembered::load(&dir, Some("GS3"), "Ashryn").aim.as_deref(),
            Some("right eye")
        );
        assert!(kept.heard(None), "aiming at nothing is news too");
        kept.save(&dir, Some("GS3"), "Ashryn");
        assert_eq!(Remembered::load(&dir, Some("GS3"), "Ashryn").aim, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_label_row_switches() {
        let mut look = AimLook::default();
        assert!(look.label);
        set(&mut look, "label", Some("off")).expect("off");
        assert!(!look.label);
        assert_eq!(rows(Some(&look))[0].value, Value::On(false));
        set(&mut look, "label", None).expect("back");
        assert!(look.label);
        assert!(set(&mut look, "label", Some("maybe")).is_err());
        assert!(set(&mut look, "colour", Some("red")).is_err());
    }
}
