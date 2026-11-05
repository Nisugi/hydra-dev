//! What a character records to the ledger: each recorder on or off in its
//! settings file's `recording` section, a row of its Logs page, read as
//! the character logs in. A
//! recorder left off is not started, so nothing of that kind is written
//! for the character; the reports still read whatever the ledger holds.

use serde::{Deserialize, Serialize};

/// The section's name in the settings file.
pub const SECTION: &str = "recording";

/// Each recorder, and the Logs page row that switches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recorder {
    /// Experience: every absorption pulse (`.exp`).
    Experience,
    /// The daily login reward (`.rewards`).
    Rewards,
    /// Silver and bounty points (`.silver`).
    Silver,
    /// Loot: items and what happened to each (`.loot`).
    Loot,
    /// Combat: every attack, flare, hit and status (`.cstats`).
    Combat,
    /// Enhancive items: every charge lost and charged-until time
    /// (`.enhancives`).
    Enhancives,
}

impl Recorder {
    /// Every recorder, in the order the page lists them.
    pub const ALL: [Recorder; 6] = [
        Recorder::Experience,
        Recorder::Rewards,
        Recorder::Silver,
        Recorder::Loot,
        Recorder::Combat,
        Recorder::Enhancives,
    ];

    /// Its row's key on the Logs page.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Recorder::Experience => "record_experience",
            Recorder::Rewards => "record_rewards",
            Recorder::Silver => "record_silver",
            Recorder::Loot => "record_loot",
            Recorder::Combat => "record_combat",
            Recorder::Enhancives => "record_enhancives",
        }
    }

    /// The recorder `key` names, if any.
    #[must_use]
    pub fn of_key(key: &str) -> Option<Recorder> {
        Recorder::ALL.into_iter().find(|r| r.key() == key)
    }

    /// Its row's label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Recorder::Experience => "Record experience",
            Recorder::Rewards => "Record login rewards",
            Recorder::Silver => "Record silver and bounty points",
            Recorder::Loot => "Record loot",
            Recorder::Combat => "Record combat",
            Recorder::Enhancives => "Record enhancives",
        }
    }

    /// Its row's help.
    #[must_use]
    pub const fn help(self) -> &'static str {
        match self {
            Recorder::Experience => {
                "Every absorption pulse kept in the ledger, for .exp and the Uberbar's day. \
                 Takes effect the next time the character logs in."
            }
            Recorder::Rewards => {
                "The daily login reward kept in the ledger, for .rewards. Takes effect the \
                 next time the character logs in."
            }
            Recorder::Silver => {
                "Every deposit, withdrawal, fee and bounty kept in the ledger, for .silver. \
                 Takes effect the next time the character logs in."
            }
            Recorder::Loot => {
                "Every item found, searched, sold and the rest kept in the ledger, for .loot. \
                 Takes effect the next time the character logs in."
            }
            Recorder::Combat => {
                "Every attack, flare, hit and status kept in the ledger as hunts, for .cstats. \
                 Takes effect the next time the character logs in."
            }
            Recorder::Enhancives => {
                "Every enhancive charge lost and charged-until time kept in the ledger, for \
                 .enhancives; off, the list is not asked for either. Takes effect the next \
                 time the character logs in."
            }
        }
    }

    /// What a player calls it, in a sentence.
    const fn said(self) -> &'static str {
        match self {
            Recorder::Experience => "Experience",
            Recorder::Rewards => "Login rewards",
            Recorder::Silver => "Silver and bounty points",
            Recorder::Loot => "Loot",
            Recorder::Combat => "Combat",
            Recorder::Enhancives => "Enhancives",
        }
    }
}

/// The `recording` section: each recorder chosen on or off, or unset, which
/// is on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recording {
    /// Experience pulses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experience: Option<bool>,
    /// The daily login reward.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rewards: Option<bool>,
    /// Silver and bounty points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silver: Option<bool>,
    /// Loot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loot: Option<bool>,
    /// Combat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat: Option<bool>,
    /// Enhancive items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enhancives: Option<bool>,
}

impl Recording {
    /// What `recorder` is set to; none, unset.
    #[must_use]
    pub const fn chosen(&self, recorder: Recorder) -> Option<bool> {
        match recorder {
            Recorder::Experience => self.experience,
            Recorder::Rewards => self.rewards,
            Recorder::Silver => self.silver,
            Recorder::Loot => self.loot,
            Recorder::Combat => self.combat,
            Recorder::Enhancives => self.enhancives,
        }
    }

    /// Whether `recorder` records: on unless switched off.
    #[must_use]
    pub fn records(&self, recorder: Recorder) -> bool {
        self.chosen(recorder).unwrap_or(true)
    }

    /// `recorder` set `on`, or unset with none: what was done.
    pub fn set(&mut self, recorder: Recorder, on: Option<bool>) -> String {
        *match recorder {
            Recorder::Experience => &mut self.experience,
            Recorder::Rewards => &mut self.rewards,
            Recorder::Silver => &mut self.silver,
            Recorder::Loot => &mut self.loot,
            Recorder::Combat => &mut self.combat,
            Recorder::Enhancives => &mut self.enhancives,
        } = on;
        match on {
            Some(true) => format!("{} is recorded from the next login.", recorder.said()),
            Some(false) => format!("{} is not recorded from the next login.", recorder.said()),
            None => format!(
                "{} is recorded, as it is unless switched off.",
                recorder.said()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_recorder_is_on_until_switched_off_and_unset_writes_nothing() {
        let mut recording = Recording::default();
        for recorder in Recorder::ALL {
            assert!(recording.records(recorder), "{recorder:?} on unless set");
            assert_eq!(Recorder::of_key(recorder.key()), Some(recorder));
            recording.set(recorder, Some(false));
            assert!(!recording.records(recorder));
            recording.set(recorder, None);
            assert!(recording.records(recorder));
        }
        assert_eq!(Recorder::of_key("record_everything"), None);
        let written = serde_json::to_string(&recording).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(written, "{}");
    }
}
