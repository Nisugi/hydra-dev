//! Reading a command report out of a completed chunk.
//!
//! A chunk consumer: the prompt is the report's boundary (see
//! `state/chunks.rs`), and the chunk holds parsed lines with `exist`, `noun`
//! and bold already typed, so this file needs no pattern for markup at all.
//!
//! # No block state machine
//!
//! **The chunk is already the report's boundary**, so "which block is open"
//! is answered by looking at the chunk's own lines rather than remembered
//! across them. There is no buffer, no opener that sets an open block, no
//! terminator that commits one.
//!
//! What remains is a pure function of one chunk, which is a better shape for
//! the same reason a classifier is: same chunk in, same answer out, and nothing
//! left dirty when a connection drops mid-report.

use super::stats::{Identity, Stat, StatKind, StatLine};
use crate::state::lines::Chunk;

/// A complete `info` report read from one chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoReport {
    /// The stat lines, in wire order, each with whether its enhanced column
    /// arrived bolded.
    pub stats: Vec<(StatKind, StatLine, bool)>,
    /// Race, profession, gender and age.
    pub identity: Identity,
}

impl InfoReport {
    /// Read an `info` report out of a chunk, or `None` if it is not one.
    ///
    /// **The header is required.** `Name: ... Race: ... Profession: ...` is
    /// `info`'s first line of prose and the report's opener. Without it, a
    /// chunk that
    /// merely contains a stat-shaped line -- a player typing one into a channel
    /// -- is not a report. That is the rule `state.rs:306-309` records for the
    /// idle warning: *"a player can say anything"*.
    ///
    /// **Nothing is returned for a chunk with no stat lines.** A caller must
    /// not be handed an empty update to apply.
    #[must_use]
    pub fn read(chunk: &Chunk) -> Option<Self> {
        let mut identity = None;
        let mut stats = Vec::new();

        for line in chunk.lines() {
            if let Some(found) = classify_identity(&line.text()) {
                // A second header in one chunk means two reports ran with no
                // prompt between. The later one wins, as it would if they had
                // arrived in separate chunks.
                identity = Some(found);
                stats.clear();
                continue;
            }
            if identity.is_none() {
                continue;
            }
            if let Some((stat, bolded)) =
                StatLine::classify_with_bold(&line.text(), &line.bold_refs())
            {
                stats.push((stat.kind, stat, bolded));
                continue;
            }
            if let (Some((gender, age)), Some(id)) =
                (classify_gender_age(&line.text()), identity.as_mut())
            {
                id.gender = Some(gender);
                id.age = Some(age);
            }
        }

        let identity = identity?;
        if stats.is_empty() {
            return None;
        }
        Some(Self { stats, identity })
    }

    /// Fold one stat line into a [`Stat`], preserving columns the line did not
    /// carry.
    ///
    /// **`normal` is only overwritten by a line that had it.** `info` sends two
    /// columns and `info full` three, so a plain `info` run after an `info full`
    /// must not erase the base values it never mentioned. That is the difference
    /// between "unknown" and "unchanged".
    #[must_use]
    pub fn merge_into(line: &StatLine, bolded: bool, previous: Stat) -> Stat {
        Stat {
            normal: line.normal().or(previous.normal),
            ascended: line.ascended().or(previous.ascended),
            enhanced: line.enhanced().or(previous.enhanced),
            // **Replaced, not `or`-ed.** Bold is a per-report observation: a
            // stat that stopped arriving bolded stopped being enhanced, because
            // the item was removed or paused. Carrying the old `true` forward
            // would make an expired enhancive permanent.
            enhanced_is_bolded: bolded,
        }
    }
}

/// Classify `info`'s opening line, which is also where race and profession live.
///
/// ```text
/// Name: Ashryn Race: Half-Elf  Profession: Ranger (shown as: Hero)
/// ```
///
/// # Three things deliberately not taken from this line
///
/// * **The name.** `<playerID>` and the `<a exist>` link are authoritative;
///   this line is not.
/// * **`(shown as: Hero)`.** A title, not a profession, so it is stripped.
/// * **Anything at all, while Shroud of Deception is up.** The spell falsifies
///   race, profession, gender and age, so they are not stored while spell
///   1212 is active -- while the numbers, which the shroud does not touch,
///   still are. **This function cannot see the
///   effect list, so the caller enforces it**; see `Character::consume_chunk`.
fn classify_identity(line: &str) -> Option<Identity> {
    let rest = line.strip_prefix("Name: ")?;
    let (_name, rest) = rest.split_once(" Race: ")?;
    let (race, profession) = rest.split_once(" Profession: ")?;
    let race = race.trim();
    // `(shown as: X)` and `(not shown)` are display titles; the profession is
    // whatever precedes the parenthesis.
    let profession = profession
        .split_once('(')
        .map_or(profession, |(before, _)| before)
        .trim();
    if race.is_empty() || profession.is_empty() {
        return None;
    }
    Some(Identity {
        race: Some(race.to_owned()),
        profession: Some(profession.to_owned()),
        ..Identity::default()
    })
}

/// Classify `info`'s second line: gender and age.
///
/// ```text
/// Gender: Male    Age: 36    Expr: 43,904,921    Level:  100
/// ```
///
/// **`Expr:` and `Level:` are read and discarded.** They change continuously
/// and `info` is a snapshot;
/// `<dialogData id='expr'>` carries the live values.
fn classify_gender_age(line: &str) -> Option<(String, u32)> {
    let rest = line.strip_prefix("Gender: ")?;
    let (gender, rest) = rest.split_once(" Age: ")?;
    let age = crate::state::numbers::grouped(rest.split_whitespace().next()?)?;
    let gender = gender.trim();
    if gender.is_empty() {
        return None;
    }
    Some((gender.to_owned(), age))
}
