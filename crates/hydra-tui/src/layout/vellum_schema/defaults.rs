//! What Vellum's window definitions lean on: the default each field takes
//! when a file leaves it out, where a line's time goes, and an icon's art.

use serde::{Deserialize, Serialize};

pub(crate) fn default_title_position() -> String {
    "top-left".to_string()
}

pub(crate) fn default_dashboard_layout() -> String {
    "horizontal".to_string()
}

pub(crate) fn default_dashboard_spacing() -> u16 {
    1
}

pub(crate) fn default_dashboard_hide_inactive() -> bool {
    // Hide inactive statuses by default so a dashboard reads as "what's wrong
    // right now" rather than a wall of dim icons. Applies to new dashboards and
    // to any saved layout that omits the field. Users can uncheck it per
    // dashboard in the editor.
    true
}

pub(crate) fn default_target_entity_id() -> String {
    "targetcount".to_string()
}

pub(crate) fn default_player_entity_id() -> String {
    "playercount".to_string()
}

pub(crate) fn default_items_entity_id() -> String {
    "items".to_string()
}

pub(crate) fn default_true() -> bool {
    true
}

pub(crate) fn default_rows() -> super::geometry::Height {
    super::geometry::Height::new(1)
}

pub(crate) fn default_cols() -> super::geometry::Width {
    super::geometry::Width::new(1)
}

pub(crate) fn default_show_border() -> bool {
    true
}

pub(crate) fn default_show_title() -> bool {
    true
}

pub(crate) fn default_transparent_background() -> bool {
    false
}

pub(crate) fn default_buffer_size() -> usize {
    10_000
}

pub(crate) fn default_border_style() -> String {
    "single".to_string()
}

pub(crate) fn default_false() -> bool {
    false
}

/// Position of timestamps relative to line content
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TimestampPosition {
    /// Append timestamp at end of line (default, e.g., "text [7:08 AM]")
    #[default]
    End,
    /// Prepend timestamp at start of line (e.g., "[7:08 AM] text")
    Start,
}

impl std::fmt::Display for TimestampPosition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TimestampPosition::End => write!(f, "end"),
            TimestampPosition::Start => write!(f, "start"),
        }
    }
}

/// The picture a layout names for an indicator or a hand. The terminal
/// draws none, so a file's choice is read and written back as it was.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconRef {
    /// The indicator's own picture, found by its id.
    #[default]
    Default,
    /// No picture: its text alone.
    None,
    /// A picture by its path.
    Image {
        /// Where the picture is.
        path: String,
    },
    /// One cell of a sheet of pictures.
    SheetCell {
        /// The sheet.
        sheet: String,
        /// The cell, counted from 1.
        cell: u32,
    },
}
