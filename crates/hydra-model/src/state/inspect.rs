//! What `appraise` and `measure` say about the one thing they are aimed at:
//! the two replies a hunt reads before a sacrifice and a briar raise.
//!
//! Stateless readers over the reply's text, for the behavior that sent the
//! command and holds its reply lines. Nothing here is folded into
//! [`GameState`](super::GameState): the answer is about one command, and the
//! behavior that asked is the one that acts on it.
//!
//! # `appraise #id`, and which line is read
//!
//! The reply runs from a line matching `The <creature> is <size> in size` to
//! the prompt, and the verdict is read off the reply's **last** line, which
//! is the size line only when the reply is one line. A creature reads
//! `enticingly frail` when it can be sacrificed; the other verdicts are
//! `susceptible to manipulation`, and a soul `stalwart and formidable`,
//! `firmly bound` or `indomitable`. No committed fixture carries an
//! `appraise` reply: the shape is UNVERIFIED here.
//!
//! Blank lines are skipped when finding the last line, so a reply that ended
//! in a blank line still reads its verdict. Whether one ever does is
//! UNVERIFIED.
//!
//! # `measure #id`
//!
//! Each reply line is tested for `to be about N percent.`, any case, and the
//! weapon is raised at 100. That is one line's question, so
//! [`measured_percent`] takes one line. No committed fixture carries this
//! reply either.

/// The line `appraise` opens with: `The <name> is <word> in size`.
///
/// Anchored at the line's start; the size word is ASCII letters, digits and
/// `_`.
#[must_use]
pub fn is_appraise_size(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("The ") else {
        return false;
    };
    rest.match_indices(" in size").any(|(at, _)| {
        rest.get(..at)
            .and_then(|head| head.rsplit_once(" is "))
            .is_some_and(|(name, word)| {
                !name.is_empty()
                    && !word.is_empty()
                    && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
    })
}

/// Whether an appraised creature reads **enticingly frail**, the test for
/// `sacrifice`, over the reply's lines before the prompt.
///
/// `None`: no size line, so this is not an `appraise` reply. Otherwise
/// whether the last non-blank line from the size line on says it.
#[must_use]
pub fn appraised_frail<'a>(reply: impl IntoIterator<Item = &'a str>) -> Option<bool> {
    let mut lines = reply.into_iter().skip_while(|line| !is_appraise_size(line));
    let first = lines.next()?;
    let last = lines
        .filter(|line| !line.trim().is_empty())
        .last()
        .unwrap_or(first);
    Some(last.contains("enticingly frail"))
}

/// The charge `measure` reports: the `N` of `to be about N percent.`, any
/// case. A hunt raises the weapon at 100.
#[must_use]
pub fn measured_percent(line: &str) -> Option<u32> {
    const LEAD: &str = "to be about ";
    const TAIL: &str = " percent.";
    let lower = line.to_ascii_lowercase();
    lower.match_indices(LEAD).find_map(|(at, _)| {
        let rest = lower.get(at + LEAD.len()..)?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !rest.get(digits..)?.starts_with(TAIL) {
            return None;
        }
        // No digits parses to nothing: `\d+` wants one or more.
        rest.get(..digits)?.parse().ok()
    })
}
