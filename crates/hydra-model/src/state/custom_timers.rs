//! The player's own timers: each a name, the list it shows in, and the
//! second it ends, by the game's clock, as a roundtime's end is.
//!
//! A Lich script sets one with `<vellumTimer id= value=>`, which reaches the
//! state as the script's dialogs do; `.timer` and a highlight set one the
//! same way. A value of 0 clears it. A timer run out is kept until it is
//! set again or cleared: what shows it decides how long a finished one
//! stays.

use std::collections::BTreeMap;

use hydra_protocol::Frame;

use super::GameState;

/// The list a timer shows in: one of the game's effect lists, or the
/// player's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum List {
    /// Active Spells.
    ActiveSpells,
    /// Buffs.
    Buffs,
    /// Debuffs.
    Debuffs,
    /// Cooldowns.
    Cooldowns,
    /// The player's own, apart from the game's.
    #[default]
    Custom,
}

impl List {
    /// Every list, the game's in their order, then the player's own.
    pub const ALL: [List; 5] = [
        List::ActiveSpells,
        List::Buffs,
        List::Debuffs,
        List::Cooldowns,
        List::Custom,
    ];

    /// The list `words` name, either case and either number: `buff`,
    /// `Buffs`, `active spell`, `spell`, the game's own `Active Spells`;
    /// none for words that name no list.
    #[must_use]
    pub fn named(words: &str) -> Option<List> {
        let words = words.trim().to_ascii_lowercase();
        let words = words.strip_suffix('s').unwrap_or(&words);
        Some(match words {
            "active spell" | "active_spell" | "spell" | "active" => List::ActiveSpells,
            "buff" => List::Buffs,
            "debuff" => List::Debuffs,
            "cooldown" => List::Cooldowns,
            "custom" | "own" => List::Custom,
            _ => return None,
        })
    }

    /// The game's dialog id for its effect list, as the effects are filed;
    /// none for the player's own.
    #[must_use]
    pub const fn game_id(self) -> Option<&'static str> {
        match self {
            List::ActiveSpells => Some("Active Spells"),
            List::Buffs => Some("Buffs"),
            List::Debuffs => Some("Debuffs"),
            List::Cooldowns => Some("Cooldowns"),
            List::Custom => None,
        }
    }

    /// What a player calls it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            List::ActiveSpells => "active spell",
            List::Buffs => "buff",
            List::Debuffs => "debuff",
            List::Cooldowns => "cooldown",
            List::Custom => "custom",
        }
    }
}

/// One timer: when it was set, when it ends, by the game's clock, and the
/// list it shows in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// The second it was set, when the clock was known.
    pub set_at: Option<u32>,
    /// The second it ends.
    pub ends: u32,
    /// The list it shows in.
    pub list: List,
}

/// The timers, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomTimers {
    by_name: BTreeMap<String, Timer>,
}

impl CustomTimers {
    /// When the timer `name` ends, if it is set.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).map(|timer| timer.ends)
    }

    /// The timer `name`, if it is set.
    #[must_use]
    pub fn timer(&self, name: &str) -> Option<&Timer> {
        self.by_name.get(name)
    }

    /// Every timer set, by name, with the second it ends.
    pub fn iter(&self) -> impl Iterator<Item = (&str, u32)> {
        self.by_name
            .iter()
            .map(|(name, timer)| (name.as_str(), timer.ends))
    }

    /// Every timer set, by name.
    pub fn timers(&self) -> impl Iterator<Item = (&str, &Timer)> {
        self.by_name
            .iter()
            .map(|(name, timer)| (name.as_str(), timer))
    }

    /// Fold `frame` in, when it sets or clears a timer, the game's second
    /// being `now`. A list it does not name is the player's own.
    pub fn read(&mut self, frame: &Frame, now: Option<u32>) {
        if let Frame::Timer {
            id,
            value,
            category,
        } = frame
        {
            if *value == 0 {
                self.by_name.remove(id);
            } else {
                let list = category
                    .as_deref()
                    .and_then(List::named)
                    .unwrap_or_default();
                self.by_name.insert(
                    id.clone(),
                    Timer {
                        set_at: now,
                        ends: *value,
                        list,
                    },
                );
            }
        }
    }
}

impl GameState {
    /// The second a timer of the player's own started now ends, `seconds`
    /// on: by the game's clock, or this machine's before the game has said.
    #[must_use]
    pub fn timer_ends_in(&self, seconds: u32) -> u32 {
        let now = self.game_time_now().unwrap_or_else(|| {
            let since = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            u32::try_from(since).unwrap_or(u32::MAX)
        });
        now.saturating_add(seconds)
    }
}
