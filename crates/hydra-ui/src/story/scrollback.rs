//! How much of a character's story and of each of its streams is kept: its
//! settings file's `scrollback` section, set on the General page. A window
//! and the web page keep as many as it says, and a number lowered lets the
//! oldest lines go at once.

use serde::{Deserialize, Serialize};

use super::{MAX_STORY, MAX_STREAM};

/// The `scrollback` section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scrollback {
    /// The story's lines kept; [`MAX_STORY`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story: Option<u32>,
    /// Each stream's lines kept; [`MAX_STREAM`] when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub streams: Option<u32>,
}

impl Scrollback {
    /// The section's name in the settings file.
    pub const SECTION: &str = "scrollback";

    /// The fewest lines either may be chosen to keep.
    pub const FEWEST: u32 = 200;

    /// The most lines either may be chosen to keep.
    pub const MOST: u32 = 20_000;

    /// The story's lines kept.
    #[must_use]
    pub fn story(&self) -> usize {
        self.story.map_or(MAX_STORY, |lines| {
            usize::try_from(lines).unwrap_or(MAX_STORY)
        })
    }

    /// Each stream's lines kept.
    #[must_use]
    pub fn streams(&self) -> usize {
        self.streams.map_or(MAX_STREAM, |lines| {
            usize::try_from(lines).unwrap_or(MAX_STREAM)
        })
    }
}
