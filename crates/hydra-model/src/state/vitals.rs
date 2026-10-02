//! The gauges: health, mana, stamina, spirit, and the rest the game draws as
//! `<progressBar>`.
//!
//! Blueprint: Cena's `cena-model/src/state/vitals.rs`.

use std::collections::BTreeMap;

use hydra_protocol::frame::ProgressBar;

/// Every gauge, by the wire's bar id. A `BTreeMap` so two replays of one
/// recording iterate alike.
pub type Vitals = BTreeMap<String, Vital>;

/// One gauge, as the wire stated it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vital {
    /// `value=`: the game's own percentage, not recomputed from the pair.
    pub percent: u32,
    /// The current amount, when `text=` states one (`health 213/223`).
    /// Signed: negative health is real.
    pub current: Option<i32>,
    /// The maximum, when `text=` states one.
    pub max: Option<i32>,
}

impl Vital {
    /// `current` and `max` together, when the bar stated both.
    #[must_use]
    pub const fn amount(self) -> Option<(i32, i32)> {
        match (self.current, self.max) {
            (Some(current), Some(max)) => Some((current, max)),
            _ => None,
        }
    }
}

impl super::GameState {
    /// One gauge by its wire id.
    #[must_use]
    pub fn vital(&self, id: &str) -> Option<Vital> {
        self.vitals.get(id).copied()
    }

    /// Health.
    #[must_use]
    pub fn health(&self) -> Option<Vital> {
        self.vital("health")
    }

    /// Mana.
    #[must_use]
    pub fn mana(&self) -> Option<Vital> {
        self.vital("mana")
    }

    /// Stamina.
    #[must_use]
    pub fn stamina(&self) -> Option<Vital> {
        self.vital("stamina")
    }

    /// Spirit.
    #[must_use]
    pub fn spirit(&self) -> Option<Vital> {
        self.vital("spirit")
    }

    /// One `<progressBar>`: an effect, the stance, experience or
    /// encumbrance, or the character's own gauge. The same shape carries them
    /// all; the enclosing dialog and the bar id tell them apart.
    pub(super) fn apply_progress_bar(&mut self, bar: &ProgressBar) {
        if self.apply_effect_bar(bar) {
            return;
        }
        // By id, not by dialog: `pbarStance` comes in both `stance` and
        // `combat`, one fact shown in two windows.
        if bar.id == "pbarStance" {
            self.character.stance = Some(bar.text.clone());
            self.character.stance_percent = Some(bar.percent);
            return;
        }
        if self.character.apply_bar(bar) {
            return;
        }
        // An appraisal opens `injuries-<exist id>` with the appraised
        // target's own `health2`: it is not the character's.
        if bar
            .dialog
            .as_deref()
            .is_some_and(|dialog| dialog.starts_with("injuries-"))
        {
            return;
        }
        self.vitals.insert(
            bar.id.clone(),
            Vital {
                percent: bar.percent,
                current: bar.amount.map(|a| a.current),
                max: bar.amount.map(|a| a.max),
            },
        );
    }
}
