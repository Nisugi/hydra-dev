//! Methods on [`Frame`](super::Frame).
//!
//! The parent holds the vocabulary; this holds what is said ABOUT a frame.

use super::Frame;

impl Frame {
    /// True for a frame that records a tag's presence without modelling it.
    ///
    /// Provided here rather than left to each caller because every consumer
    /// -- a renderer, the replay differ, the model -- needs the same
    /// predicate. It is one `matches!`, not a trait and not a config option.
    #[must_use]
    pub fn is_structural(&self) -> bool {
        matches!(self, Frame::Structural { .. })
    }

    /// A [`Frame::Structural`] for `name`, carrying `raw` verbatim.
    #[must_use]
    pub(crate) fn structural(name: &str, raw: &str) -> Self {
        Frame::Structural {
            name: name.to_owned(),
            raw: raw.to_owned(),
        }
    }
}
