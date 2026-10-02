//! Reading the things a line names: the creature, the item, every object.
//!
//! Blueprint: the line helpers in Cena's `cena-model/src/state/ledger/text.rs`,
//! which every classifier that reads a line's objects shared; the loot
//! ledger's own helpers (silver figures) are not here.
//!
//! Bold is the wire's mark for a creature, in a room listing and in a line
//! alike, and the pronoun forms (`He`, `her`) carry the same id and the same
//! bold. So the creature on a line is its first bolded object, and an item the
//! first that is not.

use hydra_protocol::frame::LinkKind;
use regex::Regex;

use super::containers::ItemRef;
use super::lines::ChunkLine;

/// Every game object on the line, in order, with whether it arrived bolded.
///
/// The object a run names even inside a clickable command (`Run::object`),
/// not only the link a click acts on.
#[must_use]
pub fn objects(line: &ChunkLine) -> Vec<(ItemRef, bool)> {
    line.runs
        .runs
        .iter()
        .filter_map(|run| {
            let object = run.object()?;
            let LinkKind::Exist { id, noun } = &object.kind else {
                return None;
            };
            Some((
                ItemRef {
                    id: id.clone(),
                    noun: noun.clone(),
                    text: object.text.clone(),
                },
                run.style.bold_depth > 0,
            ))
        })
        .collect()
}

/// The creature on the line: the first bolded object.
#[must_use]
pub fn creature(line: &ChunkLine) -> Option<ItemRef> {
    objects(line)
        .into_iter()
        .find_map(|(item, bold)| bold.then_some(item))
}

/// The item on the line: the first object that is not bolded.
#[must_use]
pub fn item(line: &ChunkLine) -> Option<ItemRef> {
    objects(line)
        .into_iter()
        .find_map(|(item, bold)| (!bold).then_some(item))
}

/// A pattern that either compiled or never matches. A test per module that
/// uses one checks its literals compile, so a typo is a red test rather than a
/// silent miss.
pub(crate) struct Pat(Option<Regex>);

impl Pat {
    pub(crate) fn new(pattern: &str) -> Self {
        Self(Regex::new(pattern).ok())
    }

    pub(crate) fn is_match(&self, text: &str) -> bool {
        self.0.as_ref().is_some_and(|re| re.is_match(text))
    }

    pub(crate) fn captures<'t>(&self, text: &'t str) -> Option<regex::Captures<'t>> {
        self.0.as_ref()?.captures(text)
    }

    #[cfg(test)]
    pub(crate) const fn compiled(&self) -> bool {
        self.0.is_some()
    }
}
