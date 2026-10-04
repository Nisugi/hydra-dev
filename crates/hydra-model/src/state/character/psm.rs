//! The PSM tables: an **open set**.
//!
//! The five categories -- `cman`, `feat`, `armor`, `shield`, `weapon` -- each
//! print a table of mnemonics and ranks. What each costs, and whether one can
//! be used now given the ranks, the gauges and the effects, is [`cost`].
//!
//! # Why this is a `BTreeMap` where `skills` is an enum
//!
//! Typed named fields are for **closed** vocabularies, and a map with
//! `is_known` for open ones. The 46 skills are closed: the game has printed
//! the same 46 for years. The PSMs are not: there are 80 combat maneuvers, 33
//! feats, 33 shield, 24 weapon and 11 armor specializations today, and
//! Simutronics adds to them.
//!
//! So a mnemonic Hydra has never heard of must still be **stored and
//! reported**, not dropped. Silently discarding unrecognised names would
//! lose a PSM the game added.
//!
//! # The table, MEASURED
//!
//! Cut from a recorded session and committed as `psm_list.xml`. The command
//! was `cman list`:
//!
//! ```text
//!   Skill                Mnemonic        Ranks Type           Category        Subcategory
//!   -------------------------------------------------------------------------------------
//!   Acrobat's Leap       acrobatsleap    0/1   Passive
//!   Combat Focus         focus           5/5   Passive
//!   Disarm Weapon        disarm          5/5   Setup          Warrior Guild
//! ```
//!
//! ## Bold means KNOWN, not maxed
//!
//! The finding that shapes this file. MEASURED across the capture's 27 rows
//! (this said 29; `tests/psm_list.rs:104` records the recount):
//!
//! | Bolded | Ranks seen |
//! |---|---|
//! | yes (9 rows) | `1/1`, `2/2`, `3/3`, `3/5`, `4/5`, `5/5` x4 |
//! | no (18 rows) | `0/1` x2, `0/2` x2, `0/5` x14 |
//!
//! **Every bolded row has ranks > 0; every unbolded row is exactly `0/n`.**
//! `Hamstring 4/5` is bolded and not maxed, which is what rules out the
//! "bold = maxed" reading. The game bolds what the character has actually
//! trained.
//!
//! The fraction says the same thing. Both are read; bold is the same
//! structural signal [`stats`](super::stats) and [`skills`](super::skills)
//! already read, so this module takes it and checks it against the fraction --
//! a disagreement would mean one of the two readings is wrong, and Hydra
//! should find out rather than pick.
//!
//! ## Bold spans WRAP across rows
//!
//! Unique to this table among the fixtures. The wire emits
//! `<popBold/><pushBold/>` mid-line, so one bold span closes and the next opens
//! inside a single row's text:
//!
//! ```text
//! <popBold/>  Combat Movement      <d ...>cmovement</d>       5/5   ...
//! ```
//!
//! A consumer that reset bold state at `ends_line` would mis-attribute every
//! row after the first. The parser tracks `bold_depth` across frames, so this
//! is handled -- but it is the reason the fixture exists rather than a
//! hand-written table.
//!
//! ## The mnemonic is a link, not plain text
//!
//! Each sits inside `<d cmd='cman HELP acrobatsleap'>acrobatsleap</d>`. The
//! parser strips the markup, so a classifier here sees the display text, and
//! this file has no pattern for markup.
//!
//! **The mnemonic column is the PSM's short name**, the same one the cost
//! table is keyed by. So the wire's own column is the key, and no outside
//! table is needed to read a table.

use std::collections::BTreeMap;

use super::vocabulary::PsmCategory;
use crate::state::lines::Chunk;

pub mod cost;

/// One PSM's ranks, as the table printed them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PsmRanks {
    /// Ranks trained.
    pub ranks: u16,
    /// The most this PSM can be trained to.
    pub max: u16,
    /// Whether the row arrived bolded, i.e. the game marks it known.
    pub known_by_bold: bool,
}

impl PsmRanks {
    /// Trained at all.
    ///
    /// Reads the **fraction**. [`Self::disagrees`] is what checks it against
    /// bold rather than assuming they agree.
    #[must_use]
    pub const fn is_known(&self) -> bool {
        self.ranks > 0
    }

    /// Trained to the maximum.
    #[must_use]
    pub const fn is_maxed(&self) -> bool {
        self.ranks > 0 && self.ranks == self.max
    }

    /// The two "is it known" signals disagree.
    ///
    /// MEASURED as never true in the capture, and asserted so by
    /// `tests/psm_list.rs`. It is exposed rather than `debug_assert`ed because
    /// a future table where they diverge is a fact about the wire Hydra
    /// should surface, not a crash.
    #[must_use]
    pub const fn disagrees(&self) -> bool {
        self.is_known() != self.known_by_bold
    }
}

/// One row of a PSM table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PsmLine {
    /// The mnemonic, which is the key: `acrobatsleap`, `focus`, `disarm`.
    pub mnemonic: String,
    /// The display name, **truncated by the game to 20 characters**.
    ///
    /// `Spiritual Lore - Ble` in the ascension table is the proof. Kept for
    /// display, never used as a key, because a truncated name is ambiguous.
    pub display_name: String,
    /// Ranks and max.
    pub ranks: PsmRanks,
    /// `Passive`, `Setup`, `Attack`, `Buff`, `Concentration`, `Martial Stance`.
    ///
    /// A `String` because the capture shows six values and the set is open,
    /// and nothing branches on it yet.
    pub kind: String,
    /// `Warrior Guild`, `Rogue Guild`, or empty.
    pub category: String,
}

/// The header that opens a PSM table, and the two forms it takes.
///
/// ```text
/// <Name>, the following Combat Maneuvers are available:     <- LIST
/// <Name>, your Combat Maneuvers are as follows:             <- INFO
/// ```
///
/// Both are read, because they carry the same table: reading only the first
/// would silently drop `CMAN INFO` output, whose rows parse fine.
#[must_use]
pub fn classify_header(line: &str) -> Option<PsmCategory> {
    let rest = line.split_once(", ")?.1;
    let heading = rest
        .strip_prefix("the following ")
        .and_then(|r| r.strip_suffix(" are available:"))
        .or_else(|| {
            rest.strip_prefix("your ")
                .and_then(|r| r.strip_suffix(" are as follows:"))
        })?;
    PsmCategory::parse_heading(heading)
}

/// The line that closes a `LIST`-form table.
///
/// The literal `   Subcategory: all` with three leading spaces. **The `INFO`
/// form has no terminator at all** -- it simply
/// stops -- which is why the chunk's prompt boundary is the real close and this
/// is only a hint.
#[must_use]
pub fn is_table_end(line: &str) -> bool {
    line.trim_start().starts_with("Subcategory:") && line.starts_with("   ")
}

impl PsmLine {
    /// Classify one row of a PSM table.
    ///
    /// Returns `None` for the header, the `---` rule, the filter footer, and
    /// anything else that is not a row.
    #[must_use]
    pub fn classify(line: &str) -> Option<Self> {
        // The rule under the header, and the header itself.
        if line.trim_start().starts_with('-') || line.contains("Mnemonic") {
            return None;
        }
        let mut fields = line.split_whitespace().peekable();

        // The display name runs until the mnemonic, which is the field before
        // the `x/y` fraction. Scan for the fraction first, since the name has
        // an unknown number of words (`Acrobat's Leap`, `Unarmed Specialist`).
        let parts: Vec<&str> = fields.by_ref().collect();
        let fraction_at = parts.iter().position(|p| p.contains('/'))?;
        // Name, then mnemonic, then the fraction: at least three fields.
        if fraction_at < 2 {
            return None;
        }
        let mnemonic = parts.get(fraction_at - 1)?;
        let display_name = parts.get(..fraction_at - 1)?.join(" ");
        let (ranks, max) = parts.get(fraction_at)?.split_once('/')?;
        let ranks = ranks.parse().ok()?;
        let max = max.parse().ok()?;
        // Everything after the fraction is Type, then Category. Both may be
        // absent; neither is parsed into a vocabulary.
        let kind = parts.get(fraction_at + 1).copied().unwrap_or("").to_owned();
        let category = parts
            .get(fraction_at + 2..)
            .map_or_else(String::new, |r| r.join(" "));

        if mnemonic.is_empty() || display_name.is_empty() {
            return None;
        }
        Some(Self {
            mnemonic: (*mnemonic).to_owned(),
            display_name,
            ranks: PsmRanks {
                ranks,
                max,
                known_by_bold: false,
            },
            kind,
            category,
        })
    }

    /// Classify a row and record whether it arrived bolded.
    ///
    /// Bold marks a **known** PSM -- see the module docs for the measurement.
    #[must_use]
    pub fn classify_with_bold(line: &str, bolded: bool) -> Option<Self> {
        let mut parsed = Self::classify(line)?;
        parsed.ranks.known_by_bold = bolded;
        Some(parsed)
    }
}

/// Every PSM table one chunk holds: its header, then its rows, until the
/// `Subcategory:` footer or the chunk's end (the `INFO` form has no footer).
///
/// The sync sends every `<category> list all all` (`snapshot.rs`,
/// `Group::sync_commands`); this is what folds the answers into the model via
/// [`PsmSet::replace_category`], so [`cost`]'s `known` test has ranks to read.
#[must_use]
pub fn read_tables(chunk: &Chunk) -> Vec<(PsmCategory, Vec<PsmLine>)> {
    let mut tables: Vec<(PsmCategory, Vec<PsmLine>)> = Vec::new();
    let mut open = false;
    for line in chunk.lines() {
        let text = line.text();
        if let Some(category) = classify_header(&text) {
            tables.push((category, Vec::new()));
            open = true;
        } else if open && is_table_end(&text) {
            open = false;
        } else if open && let Some((_, rows)) = tables.last_mut() {
            // A row's bold may be only its padding when a span wraps
            // (`tests/psm_list.rs`), so only bold with text in it counts.
            let bolded = line.bold().iter().any(|f| !f.trim().is_empty());
            rows.extend(PsmLine::classify_with_bold(&text, bolded));
        }
    }
    tables
}

impl super::Character {
    /// Fold the PSM tables a chunk holds, one category at a time.
    ///
    /// The group is marked taught only once all five categories are held:
    /// `Group::sync_commands` records that stamping it on one table would
    /// leave four empty and call them fresh.
    pub(super) fn consume_psms(&mut self, chunk: &Chunk) {
        let tables = read_tables(chunk);
        for (category, rows) in &tables {
            self.psms.replace_category(*category, rows);
        }
        if !tables.is_empty() && PsmCategory::ALL.iter().all(|c| self.psms.has_table(*c)) {
            self.taught.insert(super::snapshot::Group::Psms);
        }
    }
}

/// Every PSM the character has been told about, by category.
///
/// Open set: keyed by the wire's own mnemonic, so a PSM added to the game after
/// this code was written is stored and reported rather than dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PsmSet {
    by_category: BTreeMap<PsmCategory, BTreeMap<String, PsmRanks>>,
}

impl PsmSet {
    /// Ranks for one mnemonic in one category.
    ///
    /// `None` means the table has not been read, **or** the mnemonic is not in
    /// it. Those differ, and [`Self::has_table`] is what tells them apart.
    #[must_use]
    pub fn get(&self, category: PsmCategory, mnemonic: &str) -> Option<PsmRanks> {
        self.by_category.get(&category)?.get(mnemonic).copied()
    }

    /// Has this category's table ever been read?
    #[must_use]
    pub fn has_table(&self, category: PsmCategory) -> bool {
        self.by_category.contains_key(&category)
    }

    /// Every mnemonic known in a category, ordered.
    pub fn mnemonics(&self, category: PsmCategory) -> impl Iterator<Item = (&str, PsmRanks)> {
        self.by_category
            .get(&category)
            .into_iter()
            .flat_map(|m| m.iter().map(|(k, v)| (k.as_str(), *v)))
    }

    /// How many mnemonics are recorded for a category.
    #[must_use]
    pub fn len(&self, category: PsmCategory) -> usize {
        self.by_category.get(&category).map_or(0, BTreeMap::len)
    }

    /// Nothing recorded at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_category.is_empty()
    }

    /// Replace one category's table.
    ///
    /// **Clears that category first**, the same rule
    /// [`SkillSet::clear`](super::skills::SkillSet::clear) follows: the table
    /// lists every PSM including untrained ones at `0/n`, so nothing is lost,
    /// and a PSM that was *un*learned is only ever recorded this way.
    ///
    /// Scoped to one category because the five tables arrive from five separate
    /// commands; clearing all of them on a `cman list` would discard four
    /// tables nobody asked about.
    pub fn replace_category(&mut self, category: PsmCategory, rows: &[PsmLine]) {
        let table = self.by_category.entry(category).or_default();
        table.clear();
        for row in rows {
            table.insert(row.mnemonic.clone(), row.ranks);
        }
    }

    /// Forget every table.
    pub fn clear(&mut self) {
        self.by_category.clear();
    }
}

/// Ascension is **not** a PSM, and the wire says so three ways.
///
/// Its `<x> list all` command sits naturally beside the five PSM ones, and the
/// table's *layout* is shared; nothing else is.
///
/// MEASURED in a recorded session:
///
/// | | PSM (`cman list`) | Ascension |
/// |---|---|---|
/// | header | `the following ... are available:` | `your ... are as follows:` |
/// | terminator | `   Subcategory: all` | **none** -- ends at `<output class=""/>` |
/// | vocabulary | maneuvers (`acrobatsleap`, `disarm`) | **skills** (`agility`, `edgedweapons`, `slblessings`) |
///
/// The third row is the substantive one: ascension ranks are bought against the
/// *skill* names this crate already models in [`skills`](super::skills), which
/// is why they are not maneuver mnemonics and why a shared type would be wrong.
///
/// Whether `ascension list all all` prints the `are available:` form is
/// **UNVERIFIED** -- across five recorded sessions, `the following Ascension
/// Abilities are available:` appears zero times. A capture is still needed.
///
/// Deliberately a marker with no fields yet: the shape is known, the data is
/// not, and an interface invented for an unmeasured table would be a guess.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AscensionTable;
