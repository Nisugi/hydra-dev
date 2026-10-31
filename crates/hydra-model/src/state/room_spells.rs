//! Spells laid on a room, as the character saw them: the ones that stay
//! in the room they were cast in, and cannot be cast there again until
//! they end. Which spells, and the lines each says, are a table,
//! `data/room_spells.tsv`: a spell is added there, from lines seen in play.
//!
//! # A row
//!
//! A spell's start line lays it on the room the character is in; a beat
//! line, said while it lasts, says it is there; its stop line ends it; a
//! refusal on the character's own cast of it says one is laid there
//! already. Its time is seconds a level of its caster and seconds besides,
//! and a spell that acts on a beat ends on the last beat inside that time.
//!
//! # MEASURED: Breeze
//!
//! ```text
//! A strong breeze suddenly picks up and begins to blow around in different directions through the area!
//! A strong breeze continues to swirl through the area.        (each beat)
//! The strong breeze stops as suddenly as it arrived.
//! The spell misfires!                                          (evoked again while it blows)
//! ```
//!
//! A level 100's evoke started at 00:22:20, beat every nine seconds and
//! stopped at 00:27:17: 297 seconds, the three past the last beat of 300
//! lost.
//!
//! # Whose, and how long
//!
//! The end is known only for one the character cast itself, by its own
//! level. One another caster laid, or seen only by its beats, has no known
//! end: it lasts until its stop line, or at most what a level 100's would
//! from when it was last seen.
//!
//! Each character keeps what it saw. Characters in one room see the same
//! lines, so their records agree.

use std::collections::BTreeMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("../../data/room_spells.tsv");

/// The highest level a caster reaches, for the longest one lasts.
const TOP_LEVEL: u32 = 100;

/// How long after letting a spell go its start or refusal is the
/// character's own: the line comes with the cast, or a prompt after.
const OWN_WITHIN: u32 = 10;

/// One spell of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// The spell's name, as the game prepares it.
    pub name: String,
    starts: String,
    beats: Option<String>,
    stops: String,
    refuses: Option<String>,
    per_level: u32,
    seconds: u32,
    beat: u32,
}

impl Kind {
    /// How long one cast by a caster of `level` lasts, in seconds.
    #[must_use]
    pub fn lasts(&self, level: u32) -> u32 {
        let whole = self.per_level * level + self.seconds;
        match self.beat {
            0 => whole,
            beat => whole - whole % beat,
        }
    }
}

/// Every spell of the table, read once.
#[must_use]
pub fn kinds() -> &'static [Kind] {
    static KINDS: OnceLock<Vec<Kind>> = OnceLock::new();
    KINDS.get_or_init(|| read(TABLE))
}

/// The spell of the table named `name`, case aside.
#[must_use]
pub fn kind(name: &str) -> Option<&'static Kind> {
    kinds()
        .iter()
        .find(|kind| kind.name.eq_ignore_ascii_case(name))
}

/// The table's rows: its notes and its heading left out, and a row that
/// does not read.
fn read(table: &str) -> Vec<Kind> {
    let given = |cell: &str| (!cell.trim().is_empty()).then(|| cell.trim().to_owned());
    table
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .skip(1)
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            let [
                name,
                starts,
                beats,
                stops,
                refuses,
                per_level,
                seconds,
                beat,
            ] = cells[..]
            else {
                return None;
            };
            Some(Kind {
                name: given(name)?,
                starts: given(starts)?,
                beats: given(beats),
                stops: given(stops)?,
                refuses: given(refuses),
                per_level: per_level.trim().parse().ok()?,
                seconds: seconds.trim().parse().ok()?,
                beat: beat.trim().parse().ok()?,
            })
        })
        .collect()
}

/// One room's spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomSpell {
    /// When it ends, in server seconds, when the character cast it.
    pub ends_at: Option<u32>,
    /// When the character last saw it, in server seconds.
    pub seen_at: u32,
    /// The most it lasts from when it was seen.
    longest: u32,
}

impl RoomSpell {
    /// Whether it is still there at `now`.
    #[must_use]
    pub fn lasts_at(&self, now: u32) -> bool {
        match self.ends_at {
            Some(ends) => now < ends,
            None => now < self.seen_at.saturating_add(self.longest),
        }
    }
}

/// The spells laid on rooms, by the game's room id and the spell's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomSpells {
    laid: BTreeMap<(String, String), RoomSpell>,
}

/// Where and when a line came, for [`RoomSpells::read`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Heard<'a> {
    /// The room the character is in.
    pub room: &'a str,
    /// The server second of the line.
    pub now: u32,
    /// The spell the character has just let go, with its level: a start or
    /// refusal of that spell is its own.
    pub own: Option<(&'a str, Option<u32>)>,
}

impl RoomSpells {
    /// Read one line against `kinds`. The spell it spoke of, if any.
    pub fn read<'k>(
        &mut self,
        kinds: &'k [Kind],
        text: &str,
        heard: Heard<'_>,
    ) -> Option<&'k Kind> {
        let text = text.trim();
        let Heard { room, now, own } = heard;
        let own_level = |kind: &Kind| {
            own.filter(|(name, _)| name.eq_ignore_ascii_case(&kind.name))
                .map(|(_, level)| level)
        };
        for kind in kinds {
            let key = (room.to_owned(), kind.name.clone());
            let longest = kind.lasts(TOP_LEVEL);
            let seen = || RoomSpell {
                ends_at: None,
                seen_at: now,
                longest,
            };
            if text == kind.starts {
                let ends_at = own_level(kind)
                    .flatten()
                    .map(|level| now + kind.lasts(level));
                self.laid.insert(
                    key,
                    RoomSpell {
                        ends_at,
                        seen_at: now,
                        longest,
                    },
                );
            } else if kind.beats.as_deref() == Some(text) {
                self.laid
                    .entry(key)
                    .and_modify(|spell| spell.seen_at = now)
                    .or_insert_with(seen);
            } else if text == kind.stops {
                self.laid.remove(&key);
            } else if kind.refuses.as_deref() == Some(text) && own_level(kind).is_some() {
                self.laid.entry(key).or_insert_with(seen);
            } else {
                continue;
            }
            return Some(kind);
        }
        None
    }

    /// The spell named `name` laid on `room` at `now`, if it is.
    #[must_use]
    pub fn in_room(&self, room: &str, name: &str, now: u32) -> Option<RoomSpell> {
        let name = kind(name).map_or(name, |kind| kind.name.as_str());
        self.laid
            .get(&(room.to_owned(), name.to_owned()))
            .copied()
            .filter(|spell| spell.lasts_at(now))
    }
}

impl crate::GameState {
    /// The spell prepared is now `text`: one prepared before it, let go,
    /// may be laid on the room, its start or refusal to come.
    pub(super) fn note_spell_let_go(&mut self, text: &str) {
        let Some(was) = self.prepared.as_deref().map(str::trim) else {
            return;
        };
        if !was.eq_ignore_ascii_case(text.trim())
            && let Some(kind) = kind(was)
        {
            self.let_go = self.game_time_now().map(|now| (kind.name.clone(), now));
        }
    }

    /// One line, for the spells laid on the character's room: its own
    /// cast's end known by its level.
    pub(super) fn read_room_spell(&mut self, text: &str, at: Option<u32>) {
        let (Some(now), Some(room)) = (at, self.room.id.clone()) else {
            return;
        };
        let level = self
            .character
            .experience
            .level
            .as_deref()
            .and_then(|label| label.trim().strip_prefix("Level "))
            .and_then(|number| number.trim().parse().ok());
        let own = self
            .let_go
            .clone()
            .filter(|(_, then)| now.saturating_sub(*then) <= OWN_WITHIN);
        let heard = Heard {
            room: &room,
            now,
            own: own.as_ref().map(|(name, _)| (name.as_str(), level)),
        };
        if let Some(kind) = self.room_spells.read(kinds(), text, heard)
            && own.is_some_and(|(name, _)| name == kind.name)
        {
            self.let_go = None;
        }
    }

    /// The spell named `name` laid on the character's room now, if it is.
    #[must_use]
    pub fn room_spell_here(&self, name: &str) -> Option<RoomSpell> {
        let room = self.room.id.as_deref()?;
        self.room_spells.in_room(room, name, self.game_time_now()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STARTS: &str = "A strong breeze suddenly picks up and begins to blow around in different directions through the area!";
    const BLOWS: &str = "A strong breeze continues to swirl through the area.";
    const STOPS: &str = "The strong breeze stops as suddenly as it arrived.";
    const MISFIRES: &str = "The spell misfires!";

    fn heard(room: &str, now: u32, own: Option<u32>) -> Heard<'_> {
        Heard {
            room,
            now,
            own: own.map(|level| ("Breeze", Some(level))),
        }
    }

    /// The table reads, and Breeze lasts three seconds a level cut to its
    /// last nine-second beat: a level 100's 300 seconds are 297, a level
    /// 99's 297 whole.
    #[test]
    fn the_table_reads_and_a_breeze_lasts_to_its_last_beat() {
        let breeze = kind("breeze").expect("Breeze is in the table");
        assert_eq!(breeze.lasts(100), 297);
        assert_eq!(breeze.lasts(99), 297);
        assert_eq!(breeze.lasts(50), 144);
    }

    /// One cast by the character ends on its level's last beat; its stop
    /// line ends it at once; one seen only by its beats lasts until its
    /// stop, at most a level 100's time from its last beat seen. Each room
    /// keeps its own.
    #[test]
    fn a_spell_is_kept_by_its_room_from_start_to_stop() {
        let mut spells = RoomSpells::default();
        let read = |spells: &mut RoomSpells, text: &str, heard: Heard<'_>| {
            spells
                .read(kinds(), text, heard)
                .map(|kind| kind.name.clone())
        };
        assert_eq!(
            read(&mut spells, STARTS, heard("7503201", 1000, Some(100))).as_deref(),
            Some("Breeze")
        );
        let blowing = spells.in_room("7503201", "Breeze", 1009).unwrap();
        assert_eq!(blowing.ends_at, Some(1297));
        assert!(spells.in_room("7503201", "Breeze", 1296).is_some());
        assert!(spells.in_room("7503201", "Breeze", 1297).is_none());
        assert!(
            spells.in_room("7503114", "Breeze", 1009).is_none(),
            "another room"
        );
        // A second room, its own.
        read(&mut spells, STARTS, heard("7503114", 1100, Some(100)));
        read(&mut spells, STOPS, heard("7503201", 1100, None));
        assert!(
            spells.in_room("7503201", "Breeze", 1101).is_none(),
            "stopped"
        );
        assert_eq!(
            spells.in_room("7503114", "Breeze", 1101).unwrap().ends_at,
            Some(1397)
        );
        // Another's, walked in on.
        read(&mut spells, BLOWS, heard("7503300", 2000, None));
        assert_eq!(
            spells.in_room("7503300", "Breeze", 2001).unwrap().ends_at,
            None
        );
        assert!(spells.in_room("7503300", "Breeze", 2297).is_none());
        // A refusal of the character's own cast says one is laid there.
        read(&mut spells, MISFIRES, heard("7503400", 3000, Some(100)));
        assert!(spells.in_room("7503400", "Breeze", 3001).is_some());
        assert_eq!(
            read(&mut spells, MISFIRES, heard("7503500", 3000, None)),
            None,
            "a misfire of another spell"
        );
    }
}
