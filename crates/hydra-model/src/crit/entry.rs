//! `CritEntry`: one row of one critical-hit table.
//!
//! The enums in `crit/types.rs` are the vocabulary; this is the record built
//! out of them.
//!
//! The source tables give the damage type and location twice -- once as a
//! table key and once inside the record. The extractor asserts the two agree
//! for all 2,394 entries and keeps one copy, in `damage_type` and `location`.

use super::types::{DamageType, Location, Position, SecondaryWound};

/// The sentinel `stunned` value meaning "this crit stuns, for an unknown
/// number of rounds".
///
/// 999 is the convention the source tables use for "unknown".
pub const STUN_UNKNOWN: u16 = 999;

/// One row of one critical-hit table: what this crit does, and the message
/// that announces it.
///
/// The damage type and location appear once, in `damage_type` and
/// `location`; the extractor checked that the source's duplicate copies agree.
// Eight of the nineteen fields are booleans, and clippy's
// `struct_excessive_bools` is right that this usually means a missing enum.
// Here it does not: these eight are INDEPENDENT effects that co-occur -- a
// single crit can be fatal and amputate and stun and silence at once, and 255
// entries do set `amputated` alongside other flags. Collapsing them into an
// enum would forbid combinations the data contains. The fields also mirror
// the source tables one for one, and the digest test asserts field-for-field
// equality with them, so a "tidier" shape here would stop matching the data.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CritEntry {
    /// Which table this row is from: column 1 of the TSV.
    pub damage_type: DamageType,
    /// Where the hit landed: the row's key within its table.
    pub location: Location,
    /// Measured 0..=11.
    pub rank: u8,
    /// Extra damage. Measured 0..=88.
    pub damage: u16,
    /// The posture the crit knocks the target into; `None` when it does not
    /// change posture, which is the common case.
    pub position: Option<Position>,
    /// The crit kills the target outright.
    pub fatal: bool,
    /// Rounds of stun. Measured 0..=20, plus `STUN_UNKNOWN`.
    ///
    /// **999 means "unknown", not 999 rounds.** Exactly one entry uses it --
    /// `generic/unspecified/0`, whose message says the target is stunned
    /// without saying for how long. A caller that treats this as a duration
    /// will wait a very long time, so `stun_is_known` exists to ask.
    pub stunned: u16,
    /// The crit severs the limb at `location`.
    pub amputated: bool,
    /// **`false` in all 2,394 entries.** Kept because it is part of the table
    /// schema and a future table may set it, but it carries no information
    /// today. Measured:
    /// `cut -f9 crates/hydra-model/data/crit_tables.tsv | tail -n +2 | sort -u`
    /// prints `0` and nothing else.
    pub crippled: bool,
    /// The crit leaves the target unconscious or asleep.
    pub sleeping: bool,
    /// The crit leaves the target dazed; the tables use this for
    /// unarmed-combat crits.
    pub dazed: bool,
    /// The target favors the wounded limb. The tables leave its finer meaning
    /// undecided, so read it as a bare flag only.
    pub limb_favored: bool,
    /// Extra roundtime in seconds. Measured domain {0, 2, 5, 10, 20}.
    pub roundtime: u8,
    /// The crit prevents the target speaking or casting.
    pub silenced: bool,
    /// The crit makes the target's actions slower.
    pub slowed: bool,
    /// Rank of the wound at `location`. Measured 0..=3.
    pub wound_rank: u8,
    /// A second wound at another location; `None` for all but 156 entries.
    pub secondary_wound: Option<SecondaryWound>,
    /// The regex source that matches this crit's message, as the table
    /// writes it.
    ///
    /// Kept beside the compiled form so a caller can report *why* a line
    /// matched, and so the digest test can compare against the TSV.
    pub pattern: String,
}

impl CritEntry {
    /// Whether `stunned` is a real duration rather than the unknown sentinel.
    #[must_use]
    pub const fn stun_is_known(&self) -> bool {
        self.stunned != STUN_UNKNOWN
    }

    /// The key this entry is sorted and looked up by.
    ///
    /// VERIFIED unique across all 2,394 entries by the extractor, which
    /// refuses to write a TSV with a duplicate.
    #[must_use]
    pub const fn key(&self) -> (DamageType, Location, u8) {
        (self.damage_type, self.location, self.rank)
    }
}
