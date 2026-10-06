//! The player's own timers: each a name and the second it ends, by the
//! game's clock, as a roundtime's end is.
//!
//! A Lich script sets one with `<vellumTimer id= value=>`, which reaches the
//! state as the script's dialogs do; `.timer` and a highlight set one the
//! same way. A value of 0 clears it. A timer run out is kept until it is
//! set again or cleared: what shows it decides how long a finished one
//! stays.

use std::collections::BTreeMap;

use hydra_protocol::Frame;

/// The timers, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomTimers {
    by_name: BTreeMap<String, u32>,
}

impl CustomTimers {
    /// When the timer `name` ends, if it is set.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).copied()
    }

    /// Every timer set, by name, with the second it ends.
    pub fn iter(&self) -> impl Iterator<Item = (&str, u32)> {
        self.by_name
            .iter()
            .map(|(name, ends)| (name.as_str(), *ends))
    }

    /// Fold `frame` in, when it sets or clears a timer.
    pub fn read(&mut self, frame: &Frame) {
        if let Frame::Timer { id, value } = frame {
            if *value == 0 {
                self.by_name.remove(id);
            } else {
                self.by_name.insert(id.clone(), *value);
            }
        }
    }
}
