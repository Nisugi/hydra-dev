//! The first-word bucket index that makes matching 2,394 patterns per line
//! affordable, and the one pattern Rust's `regex` cannot compile.
//!
//! # The index is exact, not an approximation
//!
//! A pattern anchored `^Word` can only match a line whose first word is
//! `Word`, so bucketing by that word cannot lose a match. Patterns not so
//! anchored go in a residual list checked on every line.
//!
//! # Why buckets and not one `RegexSet`
//!
//! A single `RegexSet` over all 2,394 patterns is slow at this scale: its
//! lazy-DFA cache thrashes. Raising `dfa_size_limit` helps a great deal, but
//! bucketing still won on most lines in a one-off comparison, and it is
//! simpler than tuning a cache budget. Those comparison figures were not kept
//! as a reproducible bench, so they are not quoted here.
//!
//! Note on memory: a `regex` cache belongs to a `Regex` (or `RegexSet`) and is
//! pooled per concurrently-matching thread, not per session. With the tables
//! behind an `Arc`, the cost scales with worker threads, not sessions. The
//! same holds for the 2,394 separate `Regex` values this code uses, whose
//! aggregate cache footprint has not been measured.
//!
//! # A set over the residual
//!
//! The residual list (~195 unanchored patterns) was most of the cost when
//! tried one by one. It sits behind one `RegexSet` with a raised DFA budget.
//! Measured in release, warm, over every line of the 85 combat replay blobs:
//! `CritTables::parse` went from 17-20us to 1.6us per call. The set only
//! nominates; `entry_matches` still decides, so the veto is untouched.
//! `tests/combat_gate.rs` compares the result with a full scan of all 2,394
//! entries on every real fixture line, beside `tests/crit_index.rs`'s
//! synthesised ones.
//!
//! # What is verified
//!
//! `tests/crit_index.rs` compares the index against a full scan for every
//! pattern it can turn into a literal matching line. 45 patterns cannot be
//! literalised -- they carry an unescaped `(`, `)`, `|`, `{`, `}` or `$`, or
//! are unanchored -- and the test asserts that skip count is exactly 45, so a
//! pattern becoming unliteralisable is a visible change rather than a silent
//! widening of the gap. (A pattern with **escaped** parentheses, such as
//! `^Burn exposes the spine \(from the front\).`, is handled; a
//! character-class scan over the data would wrongly count it.)
//!
//! The 45 remain checked by shape rather than by match: the loader compiles
//! every pattern, and `crit_parity.rs`'s digest covers every field of every
//! entry. Synthesising a line for a pattern whose language is not a single
//! literal needs a regex-to-string generator, a larger thing than the gap it
//! would close.
//!
//! Measured shape (`tests/crit_index.rs`, which asserts each): **454 buckets,
//! 195 residual**, largest bucket 72.

use regex::{Regex, RegexSet, RegexSetBuilder};

/// The one pattern in the corpus that Rust's `regex` crate cannot compile, and
/// the rewrite that makes it compilable.
///
/// `slash/head/3` is written
/// `/^(?!.*removes skull.)Blow to head./`.
/// Rust's `regex` has no lookaround by design -- it guarantees linear time,
/// which lookaround forbids.
///
/// The lookahead exists for exactly one reason: to stop slash/head/3 stealing
/// impact/head's message, which is `/^Blow to head removes skull./`. So it is a *negative* condition on the
/// whole line and can be evaluated separately from the match, which is what
/// `EXCLUSIONS` does.
///
/// **Equivalence checked, not assumed.** Both forms were run against a
/// lookahead-capable regex engine on 10 adversarial lines -- including
/// `"Blow to headache."` (both true, the `.` is any-char) and
/// `"Blow to head removes skullcap."` (both false) -- with **0 disagreements /
/// 10**.
///
/// Rejected: the `fancy-regex` crate. A second regex engine, with backtracking
/// and no linear-time guarantee, for one entry out of 2,394, is exactly the
/// complexity that needs a requirement to pay for it. A two-line post-filter that is provably equivalent is the simplest
/// thing that works.
const EXCLUSIONS: [(&str, &str); 1] = [(
    "(?!.*removes skull.)",
    // The line this pattern must NOT match, as an ordinary regex. Kept as the
    // lookahead's own body so the relationship is legible.
    ".*removes skull.",
)];

/// The residual set's lazy-DFA budget. `RegexSet`'s default cache thrashes
/// at 2,394 patterns; at 195 the question is smaller. The cache keeps what it
/// learns until this limit, a copy for every thread that ever matches, so it
/// is memory held: this takes the combat families' gates' 8 MB.
const RESIDUAL_DFA_LIMIT: usize = 1 << 23;

/// One compiled pattern plus the exclusion its source pattern carried.
struct Compiled {
    regex: Regex,
    /// Evaluated as a veto: if this matches the line, the entry does not,
    /// however well `regex` matched. `None` for 2,393 of 2,394 entries.
    exclusion: Option<Regex>,
}

/// Compiled patterns, indexed by the first literal word of each anchored
/// pattern.
///
/// Not a `static` and not behind a `OnceLock`: an ordinary value, constructed
/// once and shared as `Arc<CritTables>` across sessions, so there is no
/// process global here to justify.
pub struct MatchIndex {
    compiled: Vec<Compiled>,
    /// `(first word, entry indices)`, sorted by word for binary search.
    buckets: Vec<(String, Vec<usize>)>,
    /// Entries whose pattern is not anchored to a literal first word. These
    /// are checked on every line.
    residual: Vec<usize>,
    /// One set over the residual patterns, so the ~195 of them cost one pass
    /// rather than 195. `None` if it would not build: the residual list is
    /// then scanned linearly.
    residual_gate: Option<RegexSet>,
}

/// A pattern that would not compile, with its index and the regex error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternError {
    /// Position of the failing pattern in the slice passed to `build`.
    pub index: usize,
    /// The regex source that failed: the entry's own pattern, or the
    /// `EXCLUSIONS` replacement when it is that half which would not compile.
    pub pattern: String,
    /// The `regex` crate's error, rendered with `to_string`.
    pub message: String,
}

impl std::fmt::Display for PatternError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "pattern {} ({:?}) does not compile: {}",
            self.index, self.pattern, self.message
        )
    }
}

impl std::error::Error for PatternError {}

impl MatchIndex {
    /// An index over no patterns, which matches nothing.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            compiled: Vec::new(),
            buckets: Vec::new(),
            residual: Vec::new(),
            residual_gate: None,
        }
    }

    /// Compile every pattern and build the index.
    ///
    /// Eager, not lazy. Measured at ~94ms for all 2,394 patterns, paid once
    /// and shared by every session; a lazy per-bucket compile is available if
    /// startup ever matters, but the median bucket is 2 patterns so there is
    /// little to win and a `OnceCell` per bucket to lose.
    ///
    /// # Errors
    ///
    /// Returns `PatternError` naming the index and the pattern if any of them
    /// fails to compile. Exactly one pattern in the shipped data needs a
    /// rewrite first (`EXCLUSIONS`); a second one appearing is a data change
    /// that must be handled deliberately rather than dropped.
    pub fn build(patterns: &[String]) -> Result<Self, PatternError> {
        let mut compiled = Vec::with_capacity(patterns.len());
        for (index, pattern) in patterns.iter().enumerate() {
            compiled.push(compile_one(index, pattern)?);
        }

        let mut by_word: std::collections::BTreeMap<String, Vec<usize>> =
            std::collections::BTreeMap::new();
        let mut residual = Vec::new();
        for (index, pattern) in patterns.iter().enumerate() {
            match anchored_first_word(pattern) {
                Some(word) => by_word.entry(word).or_default().push(index),
                None => residual.push(index),
            }
        }

        // The set is over the COMPILED sources, so the one rewritten
        // pattern is gated as rewritten; its veto still runs afterwards.
        let residual_gate = RegexSetBuilder::new(
            residual
                .iter()
                .filter_map(|&i| compiled.get(i))
                .map(|c: &Compiled| c.regex.as_str()),
        )
        .dfa_size_limit(RESIDUAL_DFA_LIMIT)
        .build()
        .ok();

        Ok(Self {
            compiled,
            buckets: by_word.into_iter().collect(),
            residual,
            residual_gate,
        })
    }

    /// The indices of every pattern matching `line`, ascending.
    ///
    /// `line` is matched with both ends stripped. Leading whitespace matters because the patterns are `^`-anchored;
    /// TRAILING whitespace matters because 2,379 of the 2,394 patterns end
    /// in an unescaped `.`, which a trailing space would satisfy. Trimming
    /// only the front would make `"Blow to head "` match, which it must not.
    #[must_use]
    pub fn matches(&self, line: &str) -> Vec<usize> {
        let line = line.trim();
        let word = leading_word(line);

        let mut hits = Vec::new();
        if let Ok(position) = self
            .buckets
            .binary_search_by(|(w, _)| w.as_str().cmp(&word))
        {
            for &index in &self.buckets[position].1 {
                if self.entry_matches(index, line) {
                    hits.push(index);
                }
            }
        }
        match &self.residual_gate {
            Some(gate) => {
                for index in hydra_mem::part(hydra_mem::Part::CombatGates, || gate.matches(line))
                    .into_iter()
                    .filter_map(|i| self.residual.get(i).copied())
                {
                    if self.entry_matches(index, line) {
                        hits.push(index);
                    }
                }
            }
            None => {
                for &index in &self.residual {
                    if self.entry_matches(index, line) {
                        hits.push(index);
                    }
                }
            }
        }
        hits.sort_unstable();
        hits
    }

    fn entry_matches(&self, index: usize, line: &str) -> bool {
        let Some(entry) = self.compiled.get(index) else {
            return false;
        };
        if !entry.regex.is_match(line) {
            return false;
        }
        // The veto. `None` for every entry but slash/head/3.
        !entry
            .exclusion
            .as_ref()
            .is_some_and(|excluded| excluded.is_match(line))
    }

    /// How many patterns carry an exclusion.
    ///
    /// The digest test asserts this is exactly 1, so a second unsupported
    /// pattern arriving in a data update goes red rather than being quietly
    /// rewritten.
    #[must_use]
    pub fn exclusion_count(&self) -> usize {
        self.compiled
            .iter()
            .filter(|c| c.exclusion.is_some())
            .count()
    }

    /// Did the residual set build? `tests/combat_gate.rs` holds it true, so
    /// a silent fall back to the linear scan is a red test, not a slow hunt.
    #[must_use]
    pub const fn residual_is_gated(&self) -> bool {
        self.residual_gate.is_some()
    }

    /// `(bucket count, residual count, largest bucket)`, for the test that
    /// keeps the index's measured shape honest.
    #[must_use]
    pub fn shape(&self) -> (usize, usize, usize) {
        (
            self.buckets.len(),
            self.residual.len(),
            self.buckets.iter().map(|(_, v)| v.len()).max().unwrap_or(0),
        )
    }
}

fn compile_one(index: usize, pattern: &str) -> Result<Compiled, PatternError> {
    let mut source = pattern.to_owned();
    let mut exclusion = None;
    for (lookahead, excluded) in EXCLUSIONS {
        if source.contains(lookahead) {
            source = source.replace(lookahead, "");
            let compiled = crate::pattern::compile_gated(excluded).map_err(|e| PatternError {
                index,
                pattern: excluded.to_owned(),
                message: e.to_string(),
            })?;
            exclusion = Some(compiled);
        }
    }
    let regex = crate::pattern::compile_gated(&source).map_err(|e| PatternError {
        index,
        pattern: pattern.to_owned(),
        message: e.to_string(),
    })?;
    Ok(Compiled { regex, exclusion })
}

/// The literal first word of a `^`-anchored pattern, lowercased.
///
/// `None` when the pattern is not anchored, or is anchored to something that
/// is not a run of letters -- those go to the residual list. A word may
/// include an apostrophe, which appears in contractions.
fn anchored_first_word(pattern: &str) -> Option<String> {
    let rest = pattern.strip_prefix('^')?;
    let word = leading_word(rest);
    if word.is_empty() {
        return None;
    }
    // A quantifier on the last letter means the first word is NOT fixed, so no
    // single bucket key describes it, and such patterns must fall through to
    // the residual list (scanned on every line).
    //
    // The one case today is `^Scaldl?ing blast peels ...` (steam/back/6). The
    // `l?` is deliberate: GemStone emits "Scaldling", which is a typo in the
    // game, and the optional `l` makes the entry match both that and the
    // "Scalding" it will emit if Simutronics ever fixes it. Bucketing keyed it
    // on "scaldl" -- a word neither spelling starts with -- so the entry was
    // unreachable for BOTH. Routing it here is what makes the hedge work.
    if matches!(
        rest[word.len()..].chars().next(),
        Some('?' | '*' | '{' | '|')
    ) {
        return None;
    }
    Some(word)
}

/// The leading run of letters and apostrophes, lowercased.
fn leading_word(text: &str) -> String {
    text.chars()
        .take_while(|c| c.is_ascii_alphabetic() || *c == '\'')
        .collect::<String>()
        .to_lowercase()
}
