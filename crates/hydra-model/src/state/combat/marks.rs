//! A closed chunk's lines as the combat reader read them, for a frontend to
//! colour: a flare, a status landing on the character, a killing blow. The
//! reader has already matched every line; this only names what it found,
//! so a frontend colours a flare without matching the line again.
//!
//! Each mark carries its line's place in the chunk and its text: a frontend
//! that keeps lines of its own finds the line by its text.

use super::event::{AttackEvent, Fact, Subject};
use super::status::StatusAction;
use crate::state::lines::ChunkLine;

/// One line of a closed chunk, and what the combat reader found it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMark {
    /// Where the line sat in the chunk.
    pub line: usize,
    /// Its text.
    pub text: String,
    /// What it was.
    pub kind: MarkKind,
}

/// What a marked line was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkKind {
    /// A flare, by its name in the combat tables: `acid`, `air_flourish`.
    Flare(String),
    /// A status landing on the character, by its name: `stunned`, `webbed`.
    StatusYou(&'static str),
    /// A blow that killed: a crit its table calls fatal.
    Fatal,
}

/// The marks of a chunk of `lines`, which the reader made `events` and
/// `facts` of and on which it read each flare `announced` (the line and the
/// flare): in line order, one a line, a killing blow over a status, a status
/// over a flare, where one line is more than one.
///
/// A flare is marked by where it was announced, not by the line its event
/// carries: a flare moves between events as it is claimed, and one held
/// over from the chunk before keeps that chunk's line.
pub(super) fn line_marks(
    events: &[AttackEvent],
    facts: &[Fact],
    announced: &[(usize, String)],
    lines: &[ChunkLine],
) -> Vec<LineMark> {
    let mut found: std::collections::BTreeMap<usize, MarkKind> =
        std::collections::BTreeMap::new();
    let mut mark = |line: usize, kind: MarkKind| {
        found.entry(line).or_insert(kind);
    };
    // An event held over from the chunk before -- a bare gesture re-opened
    // here -- keeps that chunk's lines with what it had then; so does a
    // flare held over on its own. Their crits are not this chunk's.
    for event in events.iter().filter(|event| !event.held) {
        let flares_hits = event
            .flares
            .iter()
            .filter(|flare| !flare.held)
            .flat_map(|flare| flare.hits.iter());
        for hit in event.hits.iter().chain(flares_hits) {
            if let Some(crit) = hit.crit.as_ref().filter(|crit| crit.fatal) {
                mark(crit.line, MarkKind::Fatal);
            }
        }
    }
    for fact in facts {
        if let Fact::Status {
            subject: Subject::Us,
            status,
            action: StatusAction::Add,
            line,
            ..
        } = fact
        {
            mark(*line, MarkKind::StatusYou(status.as_str()));
        }
    }
    for (line, name) in announced {
        mark(*line, MarkKind::Flare(name.clone()));
    }
    found
        .into_iter()
        .filter_map(|(line, kind)| {
            Some(LineMark {
                line,
                text: lines.get(line)?.text(),
                kind,
            })
        })
        .collect()
}
