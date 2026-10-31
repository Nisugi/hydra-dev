//! Spells laid on a room. Breeze, evoked, blows through a room on a
//! nine-second beat, and cannot be evoked there again until it stops: a
//! second evoke misfires.
//!
//! # What the game says
//!
//! ```text
//! A strong breeze suddenly picks up and begins to blow around in different directions through the area!
//! A strong breeze continues to swirl through the area.        (each beat)
//! The strong breeze stops as suddenly as it arrived.
//! The spell misfires!                                          (evoked again while it blows)
//! ```
//!
//! # How long, MEASURED
//!
//! Three seconds a level, ending on the last beat inside that. A level 100
//! caster's, evoked at 00:22:20, blew a beat every nine seconds and stopped
//! at 00:27:17: 297 seconds, 33 beats, the three seconds past the last beat
//! of 300 lost. So [`breeze_lasts`] is `3 × level` less what is left over
//! past the last beat.
//!
//! The end is known only for a breeze the character evoked itself, by its
//! own level. One another caster evoked, or seen only by its beats, has no
//! known end: it blows until its stop line, or for at most a level 100's
//! [`LONGEST`] from when it was last seen.
//!
//! Each character keeps what it saw. Characters in one room see the same
//! lines, so their records agree.

use std::collections::BTreeMap;

/// The spell's name, as the game prepares it.
pub const BREEZE: &str = "Breeze";

const STARTS: &str = "A strong breeze suddenly picks up and begins to blow around in different directions through the area!";
const BLOWS: &str = "A strong breeze continues to swirl through the area.";
const STOPS: &str = "The strong breeze stops as suddenly as it arrived.";
const MISFIRES: &str = "The spell misfires!";

/// The longest a breeze blows: a level 100 caster's.
pub const LONGEST: u32 = 297;

/// How long one evoked by a caster of `level` blows, in seconds: three a
/// level, cut to its last nine-second beat.
#[must_use]
pub const fn breeze_lasts(level: u32) -> u32 {
    let whole = level * 3;
    whole - whole % 9
}

/// One room's breeze.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomSpell {
    /// When it stops, in server seconds, when the character evoked it.
    pub ends_at: Option<u32>,
    /// When the character last saw it blow, in server seconds.
    pub seen_at: u32,
}

impl RoomSpell {
    /// Whether it still blows at `now`.
    #[must_use]
    pub fn blows(&self, now: u32) -> bool {
        match self.ends_at {
            Some(ends) => now < ends,
            None => now < self.seen_at.saturating_add(LONGEST),
        }
    }
}

/// The rooms a breeze blows in, by the game's room id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomSpells {
    by_room: BTreeMap<String, RoomSpell>,
}

/// What one line said of a breeze, for [`RoomSpells::read`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard<'a> {
    /// The room the character is in.
    pub room: &'a str,
    /// The server second of the line.
    pub now: u32,
    /// The character's level, when it has just evoked Breeze itself; none
    /// when it has not.
    pub evoked_at_level: Option<u32>,
}

impl RoomSpells {
    /// Read one line. Whether it said anything of a breeze.
    pub fn read(&mut self, text: &str, heard: Heard<'_>) -> bool {
        let Heard {
            room,
            now,
            evoked_at_level,
        } = heard;
        match text.trim() {
            STARTS => {
                let ends_at = evoked_at_level.map(|level| now + breeze_lasts(level));
                self.by_room.insert(
                    room.to_owned(),
                    RoomSpell {
                        ends_at,
                        seen_at: now,
                    },
                );
            }
            BLOWS => {
                self.by_room
                    .entry(room.to_owned())
                    .and_modify(|spell| spell.seen_at = now)
                    .or_insert(RoomSpell {
                        ends_at: None,
                        seen_at: now,
                    });
            }
            STOPS => {
                self.by_room.remove(room);
            }
            // A breeze evoked where one blows misfires: one blows here,
            // whatever was known of it.
            MISFIRES if evoked_at_level.is_some() => {
                self.by_room.entry(room.to_owned()).or_insert(RoomSpell {
                    ends_at: None,
                    seen_at: now,
                });
            }
            _ => return false,
        }
        true
    }

    /// The breeze blowing in `room` at `now`, if one is.
    #[must_use]
    pub fn in_room(&self, room: &str, now: u32) -> Option<RoomSpell> {
        self.by_room
            .get(room)
            .copied()
            .filter(|spell| spell.blows(now))
    }

    /// Forget every room: a reconnect.
    pub fn clear(&mut self) {
        self.by_room.clear();
    }
}

/// How long after letting a Breeze go its start or misfire is the
/// character's own: the line comes with the cast, or a prompt after.
const EVOKED_WITHIN: u32 = 10;

impl crate::GameState {
    /// One line, for the breeze in the character's room: its own evoke's
    /// end known by its level.
    pub(super) fn read_breeze(&mut self, text: &str, at: Option<u32>) {
        let (Some(now), Some(room)) = (at, self.room.id.clone()) else {
            return;
        };
        let evoked = self
            .breeze_evoked_at
            .is_some_and(|then| now.saturating_sub(then) <= EVOKED_WITHIN);
        let level = self
            .character
            .experience
            .level
            .as_deref()
            .and_then(|label| label.trim().strip_prefix("Level "))
            .and_then(|number| number.trim().parse().ok());
        let heard = Heard {
            room: &room,
            now,
            evoked_at_level: evoked.then_some(level).flatten(),
        };
        if self.room_spells.read(text, heard) && evoked {
            self.breeze_evoked_at = None;
        }
    }

    /// The spell prepared is now `text`: a prepared Breeze let go is the
    /// character's own evoke, its start or misfire to come.
    pub(super) fn note_breeze_let_go(&mut self, text: &str) {
        let was_breeze = self
            .prepared
            .as_deref()
            .is_some_and(|was| was.eq_ignore_ascii_case(BREEZE));
        if was_breeze && !text.trim().eq_ignore_ascii_case(BREEZE) {
            self.breeze_evoked_at = self.game_time_now();
        }
    }

    /// The breeze blowing in the character's room now, if one is.
    #[must_use]
    pub fn breeze_here(&self) -> Option<RoomSpell> {
        let room = self.room.id.as_deref()?;
        self.room_spells.in_room(room, self.game_time_now()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(room: &str, now: u32, evoked_at_level: Option<u32>) -> Heard<'_> {
        Heard {
            room,
            now,
            evoked_at_level,
        }
    }

    /// Three seconds a level, cut to the last beat: a level 100's 300
    /// seconds are 297, a level 99's 297 whole.
    #[test]
    fn a_breeze_lasts_to_its_last_beat() {
        assert_eq!(breeze_lasts(100), 297);
        assert_eq!(breeze_lasts(99), 297);
        assert_eq!(breeze_lasts(50), 144);
    }

    /// One evoked by the character ends on its level's last beat; its
    /// stop line ends it at once; one seen only by its beats blows until
    /// its stop, at most a level 100's time from its last beat seen.
    #[test]
    fn a_breeze_is_kept_by_its_room_from_start_to_stop() {
        let mut spells = RoomSpells::default();
        // Evoked at 00:22:20 by a level 100.
        assert!(spells.read(STARTS, heard("7503201", 1000, Some(100))));
        let blowing = spells.in_room("7503201", 1009).unwrap();
        assert_eq!(blowing.ends_at, Some(1297));
        assert!(spells.in_room("7503201", 1296).is_some());
        assert!(spells.in_room("7503201", 1297).is_none());
        assert!(spells.in_room("7503114", 1009).is_none(), "another room");
        assert!(spells.read(STOPS, heard("7503201", 1100, None)));
        assert!(spells.in_room("7503201", 1101).is_none(), "stopped");
        // Another's, walked in on.
        assert!(spells.read(BLOWS, heard("7503114", 2000, None)));
        assert_eq!(spells.in_room("7503114", 2001).unwrap().ends_at, None);
        assert!(spells.in_room("7503114", 2000 + LONGEST).is_none());
        // A misfire on the character's own evoke says one blows.
        assert!(spells.read(MISFIRES, heard("7503300", 3000, Some(100))));
        assert!(spells.in_room("7503300", 3001).is_some());
        assert!(
            !spells.read(MISFIRES, heard("7503400", 3000, None)),
            "a misfire of another spell"
        );
    }
}
