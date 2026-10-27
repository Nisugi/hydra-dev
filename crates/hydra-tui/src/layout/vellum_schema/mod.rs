//! A terminal layout's windows, in Vellum's layout format: each window's
//! place and chrome (`WindowBase`), and the widget it shows with that
//! widget's own settings (`WindowDef`, tagged by `widget_type`). A Vellum
//! layout file reads as it is.

use serde::{Deserialize, Serialize};

mod defaults;
pub mod geometry;
mod widgets;
mod window_def;

pub use defaults::{IconRef, TimestampPosition};
use defaults::{
    default_border_style, default_buffer_size, default_cols, default_dashboard_hide_inactive,
    default_dashboard_layout, default_dashboard_spacing, default_false, default_items_entity_id,
    default_player_entity_id, default_rows, default_show_border, default_show_title,
    default_target_entity_id, default_title_position, default_transparent_background, default_true,
};
pub use widgets::*;
pub use window_def::*;
