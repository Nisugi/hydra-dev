//! Widget configuration data structures.
//!
//! Per-widget settings structs referenced by `WindowDef` variants, plus
//! `WindowBase` (shared window geometry/chrome) and `BorderSides`.
//! Serde default fns live next to the structs that reference them.

use super::geometry::{Height, Width};
use super::{
    Deserialize, Serialize, TimestampPosition, default_border_style, default_buffer_size,
    default_cols, default_dashboard_hide_inactive, default_dashboard_layout,
    default_dashboard_spacing, default_false, default_items_entity_id, default_player_entity_id,
    default_rows, default_show_border, default_show_title, default_target_entity_id,
    default_title_position, default_transparent_background, default_true,
};

/// A window's persisted show/hide state. Replaces the old `visible: bool`.
/// `Hidden` means BOTH "don't render" AND "suppress the game from
/// auto-spawning it" — the unified-windows rule. `Ephemeral` marks a
/// session-only window (containers) that is never persisted and is wiped
/// on relog; it renders like `Shown` while alive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowVisibility {
    /// Drawn, and kept in the layout.
    #[default]
    Shown,
    /// Not drawn, and not opened when the game asks for it.
    Hidden,
    /// Drawn for this session only, never written to the layout.
    Ephemeral,
}

impl WindowVisibility {
    /// Whether the window should render.
    #[must_use]
    pub fn is_shown(&self) -> bool {
        matches!(self, WindowVisibility::Shown | WindowVisibility::Ephemeral)
    }
    /// Whether the game may auto-(re)spawn this window. Hidden suppresses it.
    #[must_use]
    pub fn allows_autospawn(&self) -> bool {
        !matches!(self, WindowVisibility::Hidden)
    }
    /// Whether this window persists to layout.toml. Ephemeral does not.
    #[must_use]
    pub fn is_persistent(&self) -> bool {
        !matches!(self, WindowVisibility::Ephemeral)
    }
}

// Written as `"shown"` or `"hidden"`; read from that or from a
// `visible = true|false`, which some layout files have. A session-only
// window is never written.
impl serde::Serialize for WindowVisibility {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(match self {
            WindowVisibility::Shown => "shown",
            WindowVisibility::Hidden => "hidden",
            WindowVisibility::Ephemeral => "ephemeral",
        })
    }
}

impl<'de> serde::Deserialize<'de> for WindowVisibility {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Compat {
            Bool(bool),
            Str(String),
        }
        match Compat::deserialize(d)? {
            // Legacy layout.toml: visible = true|false.
            Compat::Bool(true) => Ok(WindowVisibility::Shown),
            Compat::Bool(false) => Ok(WindowVisibility::Hidden),
            Compat::Str(s) => match s.to_ascii_lowercase().as_str() {
                "shown" | "visible" | "true" => Ok(WindowVisibility::Shown),
                "hidden" | "false" => Ok(WindowVisibility::Hidden),
                "ephemeral" => Ok(WindowVisibility::Ephemeral),
                other => Err(D::Error::custom(format!(
                    "invalid window visibility '{other}'"
                ))),
            },
        }
    }
}

/// What game source a window is bound to, so the client can find the ONE
/// (or several) windows a dialog/stream/container feed belongs to by id,
/// independent of the user's display name. This is the identity that
/// prevents duplicate auto-spawns and lets multiple windows share a feed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "lowercase")]
pub enum WindowBinding {
    /// A game dialog id (expr, stance, combat, encum, ...).
    Dialog(String),
    /// A game stream id (thoughts, loot, bounty, ...).
    Stream(String),
    /// A container id (session-only; not persisted).
    Container(String),
}

impl WindowBinding {
    /// The bound game id, whatever the source kind.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            WindowBinding::Dialog(id)
            | WindowBinding::Stream(id)
            | WindowBinding::Container(id) => id,
        }
    }
}

/// Which of a border's edges are drawn: written as a list of their names,
/// `["left", "right", "top", "bottom"]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<String>", into = "Vec<String>")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each edge is drawn or not on its own"
)]
pub struct BorderSides {
    /// The top edge drawn.
    pub top: bool,
    /// The bottom edge drawn.
    pub bottom: bool,
    /// The left edge drawn.
    pub left: bool,
    /// The right edge drawn.
    pub right: bool,
}

impl Default for BorderSides {
    fn default() -> Self {
        Self {
            top: true,
            bottom: true,
            left: true,
            right: true,
        }
    }
}

// Convert from TOML array format ["left", "right"] to BorderSides struct
impl From<Vec<String>> for BorderSides {
    fn from(sides: Vec<String>) -> Self {
        let mut border = Self {
            top: false,
            bottom: false,
            left: false,
            right: false,
        };

        for side in sides {
            match side.to_lowercase().as_str() {
                "top" => border.top = true,
                "bottom" => border.bottom = true,
                "left" => border.left = true,
                "right" => border.right = true,
                _ => {} // Ignore unknown sides
            }
        }

        border
    }
}

// Convert from BorderSides struct to TOML array format
impl From<BorderSides> for Vec<String> {
    fn from(border: BorderSides) -> Self {
        let mut sides = Vec::new();
        if border.top {
            sides.push("top".to_string());
        }
        if border.bottom {
            sides.push("bottom".to_string());
        }
        if border.left {
            sides.push("left".to_string());
        }
        if border.right {
            sides.push("right".to_string());
        }
        sides
    }
}

impl BorderSides {
    /// True if any side is enabled
    #[must_use]
    pub fn any(&self) -> bool {
        self.top || self.bottom || self.left || self.right
    }
}

impl WindowBase {
    fn horizontal_border_units_for(show: bool, sides: &BorderSides) -> u16 {
        if !show {
            return 0;
        }
        u16::from(sides.top) + u16::from(sides.bottom)
    }

    fn vertical_border_units_for(show: bool, sides: &BorderSides) -> u16 {
        if !show {
            return 0;
        }
        u16::from(sides.left) + u16::from(sides.right)
    }

    /// Number of rows consumed by borders (top + bottom)
    #[must_use]
    pub fn horizontal_border_units(&self) -> u16 {
        Self::horizontal_border_units_for(self.show_border, &self.border_sides)
    }

    /// Number of columns consumed by borders (left + right)
    #[must_use]
    pub fn vertical_border_units(&self) -> u16 {
        Self::vertical_border_units_for(self.show_border, &self.border_sides)
    }

    /// Rows available for the widget's interior content
    #[must_use]
    pub fn content_rows(&self) -> u16 {
        self.rows
            .get()
            .saturating_sub(self.horizontal_border_units())
    }

    /// Columns available for the widget's interior content
    #[must_use]
    pub fn content_cols(&self) -> u16 {
        self.cols.get().saturating_sub(self.vertical_border_units())
    }

    /// Apply new border visibility/sides while keeping interior size the same.
    /// Also adjusts `min_rows/max_rows/min_cols/max_cols` proportionally (if set).
    pub fn apply_border_configuration(&mut self, show_border: bool, border_sides: BorderSides) {
        let prev_horizontal = self.horizontal_border_units();
        let prev_vertical = self.vertical_border_units();

        // Calculate content dimensions (interior without borders)
        let content_rows = self.rows.get().saturating_sub(prev_horizontal).max(1);
        let content_cols = self.cols.get().saturating_sub(prev_vertical).max(1);

        // Calculate content-based min/max (if set) - None stays None
        let content_min_rows = self
            .min_rows
            .map(|m| m.saturating_sub(prev_horizontal).max(1));
        let content_max_rows = self
            .max_rows
            .map(|m| m.saturating_sub(prev_horizontal).max(1));
        let content_min_cols = self
            .min_cols
            .map(|m| m.saturating_sub(prev_vertical).max(1));
        let content_max_cols = self
            .max_cols
            .map(|m| m.saturating_sub(prev_vertical).max(1));

        // Apply new border configuration
        self.show_border = show_border && border_sides.any();
        self.border_sides = border_sides;

        let new_horizontal =
            Self::horizontal_border_units_for(self.show_border, &self.border_sides);
        let new_vertical = Self::vertical_border_units_for(self.show_border, &self.border_sides);

        // Adjust rows/cols (minimum 1)
        self.rows = Height::new((content_rows + new_horizontal).max(1));
        self.cols = Width::new((content_cols + new_vertical).max(1));

        // Adjust min/max if set (minimum 1, None stays None)
        self.min_rows = content_min_rows.map(|m| (m + new_horizontal).max(1));
        self.max_rows = content_max_rows.map(|m| (m + new_horizontal).max(1));
        self.min_cols = content_min_cols.map(|m| (m + new_vertical).max(1));
        self.max_cols = content_max_cols.map(|m| (m + new_vertical).max(1));

        // Enforce constraints on rows/cols
        if let Some(min_rows) = self.min_rows
            && self.rows.get() < min_rows
        {
            self.rows = Height::new(min_rows);
        }
        if let Some(max_rows) = self.max_rows
            && self.rows.get() > max_rows
        {
            self.rows = Height::new(max_rows);
        }
        if let Some(min_cols) = self.min_cols
            && self.cols.get() < min_cols
        {
            self.cols = Width::new(min_cols);
        }
        if let Some(max_cols) = self.max_cols
            && self.cols.get() > max_cols
        {
            self.cols = Width::new(max_cols);
        }
    }

    /// Apply a change to an optional content row (like `show_label` for encumbrance).
    /// When enabling (false -> true), adds 1 row; when disabling (true -> false), removes 1 row.
    /// Also adjusts `min_rows/max_rows` proportionally (if set).
    pub fn apply_optional_content_row(&mut self, new_show: bool, prev_show: bool) {
        if new_show == prev_show {
            return; // No change
        }

        // One row more or less, never under one.
        let moved = |rows: u16| {
            if new_show {
                rows.saturating_add(1)
            } else {
                rows.saturating_sub(1).max(1)
            }
        };

        // Adjust rows (minimum 1)
        self.rows = Height::new(moved(self.rows.get()));

        // Adjust min/max if set (minimum 1, None stays None)
        self.min_rows = self.min_rows.map(moved);
        self.max_rows = self.max_rows.map(moved);

        // Enforce constraints
        if let Some(min_rows) = self.min_rows
            && self.rows.get() < min_rows
        {
            self.rows = Height::new(min_rows);
        }
        if let Some(max_rows) = self.max_rows
            && self.rows.get() > max_rows
        {
            self.rows = Height::new(max_rows);
        }
    }
}

/// Base configuration shared by ALL widget types
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one of a window's own switches in the layout file"
)]
pub struct WindowBase {
    /// The window's name, unique in its layout.
    pub name: String,
    /// Its top row.
    #[serde(default)]
    pub row: super::geometry::Row,
    /// Its left column.
    #[serde(default)]
    pub col: super::geometry::Col,
    /// Its height in rows.
    #[serde(default = "default_rows")]
    pub rows: super::geometry::Height,
    /// Its width in columns.
    #[serde(default = "default_cols")]
    pub cols: super::geometry::Width,
    /// Whether its border is drawn.
    #[serde(default = "default_show_border")]
    pub show_border: bool,
    /// The border's style: `single`, `double`, `rounded`, `thick` or `plain`.
    #[serde(default = "default_border_style")]
    pub border_style: String,
    /// Which of the border's edges are drawn.
    #[serde(default)]
    pub border_sides: BorderSides,
    /// The border's colour, `#rrggbb`; the theme's when none.
    #[serde(default)]
    pub border_color: Option<String>,
    /// Whether its title is drawn.
    #[serde(default = "default_show_title")]
    pub show_title: bool,
    /// Its title; its name when none.
    #[serde(default)]
    pub title: Option<String>,
    /// Where on the border its title sits, as `TitlePosition` names it.
    #[serde(default = "default_title_position")]
    pub title_position: String,
    /// The colour behind it, `#rrggbb`; the theme's when none.
    #[serde(default)]
    pub background_color: Option<String>,
    /// Its text's colour, `#rrggbb`; the theme's when none.
    #[serde(default)]
    pub text_color: Option<String>,
    /// Whether what is behind it shows through.
    #[serde(default = "default_transparent_background")]
    pub transparent_background: bool,
    /// Whether it is kept from being moved or resized.
    #[serde(default)]
    pub locked: bool,
    /// The fewest rows it is shrunk to.
    #[serde(default)]
    pub min_rows: Option<u16>,
    /// The most rows it is grown to.
    #[serde(default)]
    pub max_rows: Option<u16>,
    /// The fewest columns it is shrunk to.
    #[serde(default)]
    pub min_cols: Option<u16>,
    /// The most columns it is grown to.
    #[serde(default)]
    pub max_cols: Option<u16>,
    /// Whether it is shown: `visibility = "shown"|"hidden"`, or a
    /// `visible = true|false`; shown when the file says neither.
    #[serde(default, alias = "visible")]
    pub visibility: WindowVisibility,
    /// Game source this window is bound to (dialog/stream/container id), so
    /// feeds resolve to the right window(s) regardless of display name.
    /// None for hand-placed/custom windows with no game binding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<WindowBinding>,
    /// Content alignment within widget area
    #[serde(default)]
    pub content_align: Option<String>,
    /// Speak new lines routed to this window via TTS (accessibility).
    /// Off by default; the classic thoughts/speech/main config toggles
    /// still apply on top for backward compatibility.
    #[serde(default)]
    pub tts_speak: bool,
    /// Its text size in points, kept as the file has it; a terminal has no
    /// text size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_size: Option<f32>,
    /// Its font, kept as the file has it; a terminal has one font.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// Hydra's own: another character the window shows, by its roster name
    /// (`GAME:Name`), its widgets drawing that character's state and never
    /// its story.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
}

/// Text widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextWidgetData {
    /// The streams it shows, in order.
    #[serde(default)]
    pub streams: Vec<String>,
    /// The lines it keeps.
    #[serde(default = "default_buffer_size")]
    pub buffer_size: usize,
    /// Whether long lines wrap.
    #[serde(default = "default_true")]
    pub wordwrap: bool,
    /// Whether each line shows the time it was said.
    #[serde(default)]
    pub show_timestamps: bool,
    /// Timestamp position (overrides `ui.timestamp_position` if Some)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp_position: Option<TimestampPosition>,
    /// Enable compact display mode (transforms verbose bounty text to 1-4 lines)
    #[serde(default)]
    pub compact: bool,
}

/// Room widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each shows or hides one of the room's parts"
)]
pub struct RoomWidgetData {
    /// The lines it keeps.
    #[serde(default = "default_buffer_size")]
    pub buffer_size: usize,

    /// Component visibility toggles (default: all true)
    #[serde(default = "default_true")]
    pub show_desc: bool,

    /// Whether what is in the room is shown.
    #[serde(default = "default_true")]
    pub show_objs: bool,

    /// Whether who else is in the room is shown.
    #[serde(default = "default_true")]
    pub show_players: bool,

    /// Whether the ways out are shown.
    #[serde(default = "default_true")]
    pub show_exits: bool,

    /// Display the room name within the window content (useful when borders are hidden)
    #[serde(default = "default_false")]
    pub show_name: bool,
}

/// Command input widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CommandInputWidgetData {
    /// The typed text's colour, `#rrggbb`. Named apart from the window's own
    /// `text_color`, since both are written to the same table; a file naming
    /// it `text_color` still reads, and it is written only when set.
    #[serde(default, alias = "text_color", skip_serializing_if = "Option::is_none")]
    pub input_text_color: Option<String>,
    /// The cursor's colour, `#rrggbb`.
    #[serde(default)]
    pub cursor_color: Option<String>,
    /// The colour behind the cursor, `#rrggbb`.
    #[serde(default)]
    pub cursor_background_color: Option<String>,
    /// The mark before what is typed.
    #[serde(default)]
    pub prompt_icon: Option<String>,
    /// That mark's colour, `#rrggbb`.
    #[serde(default)]
    pub prompt_icon_color: Option<String>,
    /// The colour of the rest of a command offered as it is typed,
    /// `#rrggbb`. Hydra's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_color: Option<String>,
}

/// Inventory widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventoryWidgetData {
    /// The streams it shows, in order.
    #[serde(default)]
    pub streams: Vec<String>,
    /// The lines it keeps.
    #[serde(default)]
    pub buffer_size: usize,
    /// Whether long lines wrap.
    #[serde(default = "default_true")]
    pub wordwrap: bool,
    /// Whether each line shows the time it was said.
    #[serde(default)]
    pub show_timestamps: bool,
}

/// `TabbedText` widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabbedTextWidgetData {
    /// Its tabs, in order.
    #[serde(default)]
    pub tabs: Vec<TabbedTextTab>,
    /// The lines each tab keeps.
    #[serde(default = "default_buffer_size")]
    pub buffer_size: usize,
    /// Where the tabs sit: `top` or `bottom`.
    #[serde(default = "default_tab_bar_position")]
    pub tab_bar_position: String,
    /// Whether a mark separates the tabs.
    #[serde(default)]
    pub tab_separator: bool,
    /// The shown tab's colour, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_active_color: Option<String>,
    /// The other tabs' colour, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_inactive_color: Option<String>,
    /// The colour of a tab with lines not yet seen, `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_unread_color: Option<String>,
    /// The mark before a tab with lines not yet seen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_unread_prefix: Option<String>,
}

fn default_tab_bar_position() -> String {
    "top".to_string()
}

/// Tab configuration for `TabbedText` widget
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TabbedTextTab {
    /// The tab's name, as drawn.
    pub name: String,
    /// Single stream (for compatibility) - converts to streams array
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<String>,
    /// Multiple streams (preferred) - if both set, this takes precedence
    #[serde(default)]
    pub streams: Vec<String>,
    /// Show timestamps (overrides `ui.show_timestamps` if Some)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_timestamps: Option<bool>,
    /// Ignore activity/unread indicators for this tab
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_activity: Option<bool>,
    /// Timestamp position (overrides `ui.timestamp_position` if Some)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp_position: Option<TimestampPosition>,
}

impl TabbedTextTab {
    /// Get the list of streams for this tab
    /// Handles both `stream` (singular) and `streams` (plural) fields
    #[must_use]
    pub fn get_streams(&self) -> Vec<String> {
        if !self.streams.is_empty() {
            self.streams.clone()
        } else if let Some(stream) = &self.stream {
            vec![stream.clone()]
        } else {
            vec![]
        }
    }
}

/// Progress bar widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressWidgetData {
    /// Progress feed identifier (XML progressBar id); case-sensitive
    #[serde(default)]
    pub id: Option<String>,
    /// The words drawn on the bar; the game's when none.
    #[serde(default)]
    pub label: Option<String>,
    /// The bar's colour, `#rrggbb`.
    #[serde(default)]
    pub color: Option<String>,
    /// Whether only the numbers are drawn, without the words.
    #[serde(default)]
    pub numbers_only: bool,
    /// When true, show only the current value (no label, no max)
    #[serde(default)]
    pub current_only: bool,
}

/// Countdown timer widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CountdownWidgetData {
    /// Countdown feed identifier (XML id), case-sensitive
    #[serde(default)]
    pub id: Option<String>,
    /// The words drawn before the time.
    #[serde(default)]
    pub label: Option<String>,
    /// The character the bar is drawn with.
    #[serde(default)]
    pub icon: Option<char>,
    /// The bar's colour, `#rrggbb`.
    #[serde(default)]
    pub color: Option<String>,
    /// The colour behind the bar, `#rrggbb`. Named apart from the window's
    /// own `background_color`, since both are written to the same table; a
    /// file naming it `background_color` still reads, and it is written
    /// only when set, so the two never meet.
    #[serde(
        default,
        alias = "background_color",
        skip_serializing_if = "Option::is_none"
    )]
    pub countdown_background_color: Option<String>,
    /// Keep the timer visible at rest, showing "label: 0" with an empty bar,
    /// instead of hiding when it reaches zero. Default false (hide on zero).
    #[serde(default)]
    pub show_when_zero: Option<bool>,
    /// Keep counting below zero (-1, -2, ...) after expiry instead of
    /// clamping at 0. For timers whose expiry is a window, not a moment -
    /// the pulse clock reads 0 at the earliest possible arrival and runs
    /// negative through the min..max window (up to ~-29). Default false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_past_zero: Option<bool>,
}

/// Compass widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompassWidgetData {
    /// The colour of a way out there is, `#rrggbb`; green when none.
    #[serde(default)]
    pub active_color: Option<String>,
    /// The colour of a way out there is not, `#rrggbb`; dark grey when none.
    #[serde(default)]
    pub inactive_color: Option<String>,
}

/// Map widget specific data
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MapWidgetData {
    /// Pixels per grid cell (default 16).
    #[serde(default)]
    pub zoom: Option<f32>,
}

/// The default injury/scar severity palette, indexed by level 0..=6
/// (0 = uninjured, 1-3 injuries brown→orange→red, 4-6 scars light→dark gray).
/// A doll's colours are found through
/// [`InjuryDollWidgetData::resolved_colors`].
pub const DEFAULT_INJURY_PALETTE: [&str; 7] = [
    "#333333", // 0: none
    "#aa5500", // 1: injury 1 (brown)
    "#ff8800", // 2: injury 2 (orange)
    "#ff0000", // 3: injury 3 (bright red)
    "#999999", // 4: scar 1 (light gray)
    "#777777", // 5: scar 2 (medium gray)
    "#555555", // 6: scar 3 (darker gray)
];

/// Injury doll widget specific data
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InjuryDollWidgetData {
    /// The colour of a part with no wound, `#rrggbb`; `#333333` when none.
    #[serde(default)]
    pub injury_default_color: Option<String>,
    /// The colour of a minor wound, `#rrggbb`; `#aa5500` when none.
    #[serde(default)]
    pub injury1_color: Option<String>,
    /// The colour of a moderate wound, `#rrggbb`; `#ff8800` when none.
    #[serde(default)]
    pub injury2_color: Option<String>,
    /// The colour of a severe wound, `#rrggbb`; `#ff0000` when none.
    #[serde(default)]
    pub injury3_color: Option<String>,
    /// The colour of a minor scar, `#rrggbb`; `#999999` when none.
    #[serde(default)]
    pub scar1_color: Option<String>,
    /// The colour of a moderate scar, `#rrggbb`; `#777777` when none.
    #[serde(default)]
    pub scar2_color: Option<String>,
    /// The colour of a severe scar, `#rrggbb`; `#555555` when none.
    #[serde(default)]
    pub scar3_color: Option<String>,
    /// The pictures a doll is drawn with, by name, kept as the file has it;
    /// the terminal draws its doll in characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doll_set: Option<String>,
}

impl InjuryDollWidgetData {
    /// The seven colours, none to the worst scar, each the window's own
    /// `injury*_color` or `scar*_color` where it sets one, else
    /// [`DEFAULT_INJURY_PALETTE`]'s.
    #[must_use]
    pub fn resolved_colors(&self) -> [String; 7] {
        let overrides = [
            &self.injury_default_color,
            &self.injury1_color,
            &self.injury2_color,
            &self.injury3_color,
            &self.scar1_color,
            &self.scar2_color,
            &self.scar3_color,
        ];
        std::array::from_fn(|i| {
            overrides[i]
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_INJURY_PALETTE[i].to_string())
        })
    }
}

/// Indicator widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndicatorWidgetData {
    /// The text drawn for it.
    #[serde(default)]
    pub icon: Option<String>,
    /// The indicator it shows, by the game's id.
    #[serde(default)]
    pub indicator_id: Option<String>,
    /// Its colour while off, `#rrggbb`.
    #[serde(default = "default_indicator_inactive_color")]
    pub inactive_color: Option<String>,
    /// Its colour while on, `#rrggbb`.
    #[serde(default = "default_indicator_active_color")]
    pub active_color: Option<String>,
    /// An older file's word for its state; read, not written.
    #[serde(default)]
    pub default_status: Option<String>,
    /// An older file's word for its colour; read, not written.
    #[serde(default)]
    pub default_color: Option<String>,
}

/// How a dashboard is laid out, read from its `dashboard_layout` setting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DashboardLayout {
    /// In one row.
    Horizontal,
    /// In one column.
    Vertical,
    /// In a grid of so many rows and columns.
    Grid {
        /// Its rows.
        rows: usize,
        /// Its columns.
        cols: usize,
    },
    /// Left to right, wrapping at the edge.
    Flow,
}

impl DashboardLayout {
    /// Parse a `dashboard_layout` string: `horizontal`/`vertical`/`flow`, or
    /// `grid:RxC` (e.g. `grid:2x3`). Anything unrecognized falls back to
    /// horizontal.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        let lower = value.to_lowercase();
        if lower.starts_with("grid")
            && let Some(spec) = lower.split(':').nth(1)
        {
            let parts: Vec<_> = spec.split('x').collect();
            if parts.len() == 2
                && let (Ok(r), Ok(c)) = (parts[0].parse::<usize>(), parts[1].parse::<usize>())
                && r > 0
                && c > 0
            {
                return DashboardLayout::Grid { rows: r, cols: c };
            }
        }
        match lower.as_str() {
            "vertical" => DashboardLayout::Vertical,
            "flow" => DashboardLayout::Flow,
            _ => DashboardLayout::Horizontal,
        }
    }
}

/// Dashboard widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardWidgetData {
    /// Layout direction: "horizontal", "vertical", or "grid:RxC"
    #[serde(default = "default_dashboard_layout", rename = "dashboard_layout")]
    pub layout: String,
    /// Spacing between indicators (characters)
    #[serde(default = "default_dashboard_spacing", rename = "dashboard_spacing")]
    pub spacing: u16,
    /// Hide inactive indicators (value = 0)
    #[serde(
        default = "default_dashboard_hide_inactive",
        rename = "dashboard_hide_inactive"
    )]
    pub hide_inactive: bool,
    /// Indicator definitions (id/icon/colors)
    #[serde(default, rename = "dashboard_indicators")]
    pub indicators: Vec<DashboardIndicatorDef>,
}

/// One indicator a dashboard shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardIndicatorDef {
    /// The indicator, by the game's id.
    pub id: String,
    /// The text drawn for it.
    #[serde(default)]
    pub icon: String,
    /// Its colours, off then on, `#rrggbb`.
    #[serde(default)]
    pub colors: Vec<String>,
    /// A group drawn in one cell, each of its indicators that is on drawn
    /// over the others there: bleeding, poison and disease sharing a square.
    /// Empty: a cell of its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub stack: String,
}

impl DashboardWidgetData {
    /// The cells drawn: one for each indicator alone, one for each group
    /// that shares a `stack`, so a dashboard is as tall as what it holds.
    #[must_use]
    pub fn cell_count(&self) -> usize {
        let mut seen: Vec<String> = Vec::new();
        let mut count = 0;
        for def in &self.indicators {
            if def.stack.is_empty() {
                count += 1;
            } else {
                let key = def.stack.to_lowercase();
                if !seen.contains(&key) {
                    seen.push(key);
                    count += 1;
                }
            }
        }
        count
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the default of a setting that may be unset"
)]
fn default_indicator_active_color() -> Option<String> {
    Some("#00ff00".to_string())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the default of a setting that may be unset"
)]
fn default_indicator_inactive_color() -> Option<String> {
    Some("#555555".to_string())
}

/// Hand widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandWidgetData {
    /// Optional icon prefix (e.g., "L:", "R:", "S:")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Icon color (falls back to window/text color if None)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_color: Option<String>,
    /// Text color override (also overrides link color if set).
    // Renamed from `text_color` to avoid a `#[serde(flatten)]` key collision
    // with `WindowBase.text_color`. `alias` keeps old configs readable.
    #[serde(default, alias = "text_color", skip_serializing_if = "Option::is_none")]
    pub hand_text_color: Option<String>,
    /// Status-driven icon states, first match wins (hotbar-style). A
    /// matched state's icon/text replace the static icon while its
    /// condition holds; no match falls through to the static settings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<HandIconState>,
    /// Hydra's own: which hand, `left`, `right` or `spell`; none, the
    /// window's name says, as Vellum has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<String>,
}

/// One condition-driven hand icon state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandIconState {
    /// The condition it holds while.
    pub when: hydra_ui::condition::Condition,
    /// The picture while it holds, kept as the file has it; none keeps the
    /// usual one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<super::IconRef>,
    /// TUI text prefix while the state holds (the TUI renders no images).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Icon color override while the state holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_color: Option<String>,
}

/// How an effect's time left is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    /// `[HH:MM]` from an hour, `[MM:SS]` under.
    #[default]
    Vellum,
    /// `[2h39]` from an hour, `[2m39]` under.
    Units,
    /// `2:39:12` from an hour, `39:12` under.
    Clock,
}

impl TimeFormat {
    /// `seconds` left, written so.
    #[must_use]
    pub fn left(self, seconds: u32) -> String {
        let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        match (self, hours > 0) {
            (Self::Vellum, true) => format!("[{hours:02}:{minutes:02}]"),
            (Self::Vellum, false) => format!("[{minutes:02}:{seconds:02}]"),
            (Self::Units, true) => format!("[{hours}h{minutes:02}]"),
            (Self::Units, false) => format!("[{minutes}m{seconds:02}]"),
            (Self::Clock, true) => format!("{hours}:{minutes:02}:{seconds:02}"),
            (Self::Clock, false) => format!("{minutes}:{seconds:02}"),
        }
    }
}

/// Active effects widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveEffectsWidgetData {
    /// The list it shows: `Buffs`, `Debuffs`, `Cooldowns` or `ActiveSpells`.
    pub category: String,
    /// How each effect's time left is written. Hydra's own.
    #[serde(default)]
    pub time_format: TimeFormat,
}

/// Performance widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each shows or hides one measure"
)]
pub struct PerformanceWidgetData {
    /// Whether it measures at all.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Whether frames a second are shown.
    #[serde(default = "default_true")]
    pub show_fps: bool,
    /// Whether the time to draw is shown.
    #[serde(default = "default_true")]
    pub show_render_times: bool,
    /// Whether the time spent in the interface is shown.
    #[serde(default = "default_true")]
    pub show_ui_times: bool,
    /// Whether the time to wrap lines is shown.
    #[serde(default = "default_true")]
    pub show_wrap_times: bool,
    /// Whether what came over the network is shown.
    #[serde(default = "default_true")]
    pub show_net: bool,
    /// Whether the time to read the game's stream is shown.
    #[serde(default = "default_true")]
    pub show_parse: bool,
    /// Whether the events handled are shown.
    #[serde(default = "default_true")]
    pub show_events: bool,
    /// Whether the processor's use is shown.
    #[serde(default = "default_true")]
    pub show_cpu: bool,
    /// Whether memory used is shown.
    #[serde(default = "default_true")]
    pub show_memory: bool,
    /// Whether the lines kept are shown.
    #[serde(default = "default_true")]
    pub show_lines: bool,
    /// Whether the time running is shown.
    #[serde(default = "default_true")]
    pub show_uptime: bool,
    /// Whether the slowest moments are listed.
    #[serde(default = "default_true")]
    pub show_spike_log: bool,
    /// Whether each window's own times are shown.
    #[serde(default = "default_true")]
    pub show_per_window: bool,
    /// Draw trend sparklines next to rows that have a series.
    #[serde(default = "default_true")]
    pub sparklines: bool,
}

impl Default for PerformanceWidgetData {
    fn default() -> Self {
        Self {
            enabled: true,
            show_fps: true,
            show_render_times: true,
            show_ui_times: true,
            show_wrap_times: true,
            show_net: true,
            show_parse: true,
            show_events: true,
            show_cpu: true,
            show_memory: true,
            show_lines: true,
            show_uptime: true,
            show_spike_log: true,
            show_per_window: true,
            sparklines: true,
        }
    }
}

/// Targets widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TargetsWidgetData {
    /// The game's id for the count it shows.
    #[serde(default = "default_target_entity_id")]
    pub entity_id: String,
    /// Show count of filtered body parts (arms, tentacles, etc.) on bottom border
    #[serde(default)]
    pub show_body_part_count: bool,
    /// Status display position: "start" or "end" (overrides global config if set)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_position: Option<String>,
}

/// A creature field's settings, kept as the file has them; the terminal
/// has no creature field. Its keys must not be any of `WindowBase`'s, which
/// are written to the same table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatureFieldWidgetData {
    /// Draw the perspective floor grid.
    #[serde(default = "default_true")]
    pub show_grid: bool,
    /// Draw the left-to-right targeting order pips along the bottom.
    #[serde(default)]
    pub show_order: bool,
    /// `target_next/target_previous` wrap from the field's last creature back
    /// to the first (off: the step is a no-op at either end). Corpses are
    /// always skipped regardless — the game cannot target dead creatures.
    #[serde(default = "default_true")]
    pub cycle_wrap: bool,
}

impl Default for CreatureFieldWidgetData {
    fn default() -> Self {
        Self {
            show_grid: true,
            show_order: false,
            cycle_wrap: true,
        }
    }
}

/// Players widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayersWidgetData {
    /// The game's id for the count it shows.
    #[serde(default = "default_player_entity_id")]
    pub entity_id: String,
}

/// Items widget specific data (for room objects/items on ground)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemsWidgetData {
    /// The game's id for what it shows.
    #[serde(default = "default_items_entity_id")]
    pub entity_id: String,
}

/// Container widget specific data (for container windows like bags, backpacks)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerWidgetData {
    /// Container title to display (e.g., "Bandolier", "Backpack")
    /// Matched case-insensitively against container titles from the game
    #[serde(default)]
    pub container_title: String,
}

/// Dialog panel widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DialogPanelWidgetData {
    /// Dialog id this panel renders (e.g. "combat"). Its content comes
    /// from `ui_state.dialog_store`, accumulated from the game's dialogData.
    #[serde(default)]
    pub dialog_id: String,
}

/// Spacer widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpacerWidgetData {
    // No extra fields currently
}

/// Quickbar widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickbarWidgetData {
    // No extra fields currently
}

/// Hotkeybar widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HotkeybarWidgetData {
    /// Name of the bar in hotbars.toml this window displays
    #[serde(default = "default_hotkeybar_bar")]
    pub bar: String,
    /// "horizontal" (buttons flow on one row) or "vertical" (one per row)
    #[serde(default = "default_hotkeybar_orientation")]
    pub orientation: String,
}

pub(crate) fn default_hotkeybar_bar() -> String {
    "default".to_string()
}

pub(crate) fn default_hotkeybar_orientation() -> String {
    "horizontal".to_string()
}

/// Quickbar entry definition for custom quickbars
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum QuickbarEntryConfig {
    /// A link that types a command.
    Link {
        /// The words on it.
        label: String,
        /// What it types.
        command: String,
        /// What is shown in the story when it is pressed; the command when none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        echo: Option<String>,
    },
    /// A link to an object, which opens the object's menu.
    MenuLink {
        /// The words on it.
        label: String,
        /// The object's id.
        exist: String,
        /// The object's noun.
        noun: String,
    },
    /// A mark between entries.
    #[serde(alias = "sep")]
    Separator,
}

/// Custom quickbar definition
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuickbarDefinition {
    /// The bar's id.
    pub id: String,
    /// Its title; its id when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its entries, in order.
    #[serde(default)]
    pub entries: Vec<QuickbarEntryConfig>,
}

/// Custom quickbar configuration
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QuickbarsConfig {
    /// The bars made by hand.
    #[serde(default)]
    pub custom: Vec<QuickbarDefinition>,
    /// The bar shown first, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// Spells window widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpellsWidgetData {
    // No extra fields currently - uses "spells" stream
}

/// The missing effects window, which has no settings: what is tracked is
/// the character's own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MissingSpellsWidgetData {}

/// The tree of everything carried, which has no settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ContainersWidgetData {}

/// The bestiary window, which has no settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BestiaryViewWidgetData {}

/// Multi-account cards: which rows each character's card shows.
///
/// Every element is opt-in per field rather than a fixed card template,
/// because what matters differs by playstyle -- a healer wants dolls, a
/// caster wants mind state. Defaults are the four that answer "is this
/// character in trouble right now": vitals, RT, status glyphs and the group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each shows or hides one of a card's rows"
)]
pub struct MultiAccountWidgetData {
    /// Health/mana/stamina/spirit bars.
    pub show_vitals: bool,
    /// Roundtime and casttime, interpolated from the peer's own clock.
    pub show_rt: bool,
    /// Compact colored glyph row (stunned, bleeding, hidden, ...).
    pub show_status: bool,
    /// Injury doll per card, drawn with YOUR installed doll art and the
    /// peer's reported wounds. Peers ship an injuries map, not art, so a
    /// character using custom doll art shows on yours -- sending each peer's
    /// variant and calibration is a later addition.
    pub show_injuries: bool,
    /// Mind state bar.
    pub show_mind: bool,
    /// Combat stance bar.
    pub show_stance: bool,
    /// Unabsorbed field experience, with a warning when at or near the cap --
    /// the point of watching it is knowing when to go absorb.
    pub show_field_exp: bool,
    /// Encumbrance bar.
    pub show_encumbrance: bool,
    /// Room name, and the "not with you" cue when it differs from yours.
    pub show_room: bool,
    /// Include a card for this character, sorted first and accent-marked.
    /// On by default: without it a group of three shows only two cards, and
    /// the others have nothing to be compared against.
    pub show_self: bool,
    /// Show absolute vitals ("51/51") instead of percentages, where the peer
    /// has reported them. Percentages remain the fallback.
    pub show_absolute_vitals: bool,
    /// Hands, and the spell being prepared.
    pub show_hands: bool,
    /// Debuffs and cooldowns, filtered by `effect_filter`.
    pub show_effects: bool,
    /// Which effect categories to draw, in order. Defaults to the two that
    /// answer "is this character in trouble" -- active spells and buffs are
    /// long lists that would bury the card.
    pub effect_categories: Vec<String>,
    /// Case-insensitive substrings; an effect shows only if its name contains
    /// one of these. Empty means show everything in the chosen categories.
    ///
    /// A filter rather than a fixed list because effect names vary by
    /// profession and society, and a hardcoded set would be wrong for
    /// somebody. Empty-means-all keeps the first run useful: you see
    /// everything, then narrow it.
    pub effect_filter: Vec<String>,
    /// Cap on effects drawn per card, after filtering. Six characters with
    /// unbounded lists is unreadable regardless of the filter.
    pub max_effects: usize,
    /// Rows drawn on the same line as the row above them, by row id.
    ///
    /// Short rows waste a full line each: RT is one label and the status
    /// icons are a compact strip, so they pair naturally. Defaults to pairing
    /// those two, which is the combination every card wants.
    pub merged_rows: Vec<String>,
    /// Row order within a card, top to bottom. Names match the toggles:
    /// "status", "vitals", "rt", "hands", "effects", "mind", "stance",
    /// "`field_exp`", "encumbrance", "injuries". The room id is not a row --
    /// it renders in the card header, gated by `show_room`.
    ///
    /// Rows not listed are appended in their default order, so an old config
    /// (or a partial list) still shows everything -- a missing name hides
    /// nothing, it just does not reposition it.
    pub row_order: Vec<String>,
    /// Relative widths of the card's row columns; the LENGTH is the column
    /// count. `[1.0]` (default) is the classic single vertical panel;
    /// `[1.0, 1.4]` is a doll column with a wider info column beside it.
    /// Same idea as the window Group system's size weights.
    pub card_column_weights: Vec<f32>,
    /// Row id -> column index (0-based). Rows not listed sit in column 0;
    /// indices past the last column clamp to it, so shrinking the column
    /// count never hides a row.
    pub card_row_columns: std::collections::BTreeMap<String, usize>,
    /// Card order: "group" keeps clustered characters together (default),
    /// "name" sorts alphabetically, "port" is connection order.
    pub sort_by: String,
    /// Cards per row before wrapping. 0 means fit as many as the window is
    /// wide enough for.
    pub columns: usize,
    /// Card width in points.
    pub card_width: f32,
}

impl Default for MultiAccountWidgetData {
    fn default() -> Self {
        Self {
            show_vitals: true,
            show_rt: true,
            show_status: true,
            show_injuries: true,
            show_mind: false,
            show_stance: false,
            show_field_exp: false,
            merged_rows: vec!["status".to_string()],
            row_order: Vec::new(),
            sort_by: "group".to_string(),
            show_encumbrance: false,
            show_room: true,
            show_self: true,
            show_absolute_vitals: true,
            show_hands: false,
            show_effects: true,
            effect_categories: vec!["Debuffs".to_string(), "Cooldowns".to_string()],
            effect_filter: Vec::new(),
            max_effects: 4,
            columns: 0,
            card_width: 150.0,
            card_column_weights: vec![1.0],
            card_row_columns: std::collections::BTreeMap::new(),
        }
    }
}

/// One row of a character's card, written in the file by its name
/// (`id`, `from_id`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardRow {
    /// The roundtime.
    Rt,
    /// The statuses.
    Status,
    /// The vitals.
    Vitals,
    /// What is in each hand.
    Hands,
    /// The effects.
    Effects,
    /// The mind.
    Mind,
    /// The stance.
    Stance,
    /// The field experience.
    FieldExp,
    /// The encumbrance.
    Encumbrance,
    /// The injuries.
    Injuries,
}

impl CardRow {
    /// Default top-to-bottom order. Roundtime leads -- the most time-critical
    /// value on the card -- with the status icons sharing its line.
    pub const ALL: [CardRow; 10] = [
        CardRow::Rt,
        CardRow::Status,
        CardRow::Vitals,
        CardRow::Hands,
        CardRow::Effects,
        CardRow::Mind,
        CardRow::Stance,
        CardRow::FieldExp,
        CardRow::Encumbrance,
        CardRow::Injuries,
    ];

    /// The TOML/config string for this row (`row_order`, `merged_rows`).
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            CardRow::Rt => "rt",
            CardRow::Status => "status",
            CardRow::Vitals => "vitals",
            CardRow::Hands => "hands",
            CardRow::Effects => "effects",
            CardRow::Mind => "mind",
            CardRow::Stance => "stance",
            CardRow::FieldExp => "field_exp",
            CardRow::Encumbrance => "encumbrance",
            CardRow::Injuries => "injuries",
        }
    }

    /// Parse a config string; unknown (stale) names yield None and are
    /// dropped rather than rendering as phantom rows.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|row| row.id() == id)
    }

    /// Human label for the editor list.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            CardRow::Rt => "Roundtime",
            CardRow::Status => "Status icons",
            CardRow::Vitals => "Vitals",
            CardRow::Hands => "Hands / casting",
            CardRow::Effects => "Debuffs & cooldowns",
            CardRow::Mind => "Mind state",
            CardRow::Stance => "Stance",
            CardRow::FieldExp => "Field experience",
            CardRow::Encumbrance => "Encumbrance",
            CardRow::Injuries => "Injury doll",
        }
    }

    /// Whether this is one of the BIG rows -- the vitals block and the
    /// injury doll. A big row never squeezes onto a compact horizontal
    /// strip (an RT label's line); the doll instead opens a side column
    /// (see `may_join`).
    #[must_use]
    pub fn full_width(self) -> bool {
        matches!(self, CardRow::Vitals | CardRow::Injuries)
    }

    /// Whether this row may share the given horizontal line: compact rows
    /// only. Big rows (vitals, doll) never squeeze onto a strip -- putting
    /// the doll BESIDE other rows is what card columns are for
    /// (`card_column_weights` / `card_row_columns`), where each column
    /// stacks vertically at a proper width.
    #[must_use]
    pub fn may_join(self, line: &[CardRow]) -> bool {
        !self.full_width() && line.iter().all(|other| !other.full_width())
    }

    /// Whether the row fills the width it is given (bars and the doll) or
    /// sizes to its own content (labels, icon strips). Decides width shares
    /// when rows share a line.
    #[must_use]
    pub fn stretches(self) -> bool {
        match self {
            CardRow::Vitals
            | CardRow::Mind
            | CardRow::Stance
            | CardRow::FieldExp
            | CardRow::Encumbrance
            | CardRow::Injuries => true,
            CardRow::Rt | CardRow::Status | CardRow::Hands | CardRow::Effects => false,
        }
    }
}

impl MultiAccountWidgetData {
    /// Rows in display order, paired with whether each is shown. Rows missing
    /// from `row_order` keep their default position, so a partial list never
    /// hides anything -- the checkbox is what hides.
    #[must_use]
    pub fn ordered_rows(&self) -> Vec<(CardRow, bool)> {
        let mut order: Vec<CardRow> = self
            .row_order
            .iter()
            .filter_map(|name| CardRow::from_id(name))
            .collect();
        for row in CardRow::ALL {
            if !order.contains(&row) {
                order.push(row);
            }
        }
        order
            .into_iter()
            .map(|row| (row, self.row_shown(row)))
            .collect()
    }

    /// Whether a row is currently enabled. Exhaustive: a new row cannot ship
    /// with a checkbox that silently toggles nothing.
    #[must_use]
    pub fn row_shown(&self, row: CardRow) -> bool {
        match row {
            CardRow::Status => self.show_status,
            CardRow::Vitals => self.show_vitals,
            CardRow::Rt => self.show_rt,
            CardRow::Hands => self.show_hands,
            CardRow::Effects => self.show_effects,
            CardRow::Mind => self.show_mind,
            CardRow::Stance => self.show_stance,
            CardRow::FieldExp => self.show_field_exp,
            CardRow::Encumbrance => self.show_encumbrance,
            CardRow::Injuries => self.show_injuries,
        }
    }

    /// Enable or disable a row.
    pub fn set_row_shown(&mut self, row: CardRow, on: bool) {
        match row {
            CardRow::Status => self.show_status = on,
            CardRow::Vitals => self.show_vitals = on,
            CardRow::Rt => self.show_rt = on,
            CardRow::Hands => self.show_hands = on,
            CardRow::Effects => self.show_effects = on,
            CardRow::Mind => self.show_mind = on,
            CardRow::Stance => self.show_stance = on,
            CardRow::FieldExp => self.show_field_exp = on,
            CardRow::Encumbrance => self.show_encumbrance = on,
            CardRow::Injuries => self.show_injuries = on,
        }
    }

    /// Raw membership in the merge set -- what the config STORES. The editor
    /// reads and writes this; only the renderer applies the positional "first
    /// row cannot merge" rule. Conflating the two was a data-loss bug: the
    /// view snapshot read the positional answer (false for whatever row was
    /// first) and wrote it back on any unrelated edit, deleting the stored
    /// flag.
    #[must_use]
    pub fn row_merge_flag(&self, row: CardRow) -> bool {
        self.merged_rows.iter().any(|r| r == row.id())
    }

    /// Whether this row RENDERS on the line above it: stored flag, unless the
    /// row is first (nothing above it to join).
    #[must_use]
    pub fn row_merged(&self, row: CardRow) -> bool {
        if self
            .ordered_rows()
            .first()
            .is_some_and(|(first, _)| *first == row)
        {
            return false;
        }
        self.row_merge_flag(row)
    }

    /// Set or clear a row's merge-with-above flag.
    pub fn set_row_merged(&mut self, row: CardRow, merged: bool) {
        let present = self.merged_rows.iter().position(|r| r == row.id());
        match (merged, present) {
            (true, None) => self.merged_rows.push(row.id().to_string()),
            (false, Some(idx)) => {
                self.merged_rows.remove(idx);
            }
            _ => {}
        }
    }

    /// Column weights sanitized for layout: at least one column, every
    /// weight positive. Garbage in the config degrades to equal columns
    /// rather than a zero-width or vanished one.
    #[must_use]
    pub fn column_weights(&self) -> Vec<f32> {
        let mut weights: Vec<f32> = self
            .card_column_weights
            .iter()
            .map(|w| if w.is_finite() && *w > 0.0 { *w } else { 1.0 })
            .collect();
        if weights.is_empty() {
            weights.push(1.0);
        }
        weights
    }

    /// Which column a row renders in, clamped to the columns that exist --
    /// an assignment to a removed column lands in the last one instead of
    /// hiding the row.
    #[must_use]
    pub fn row_column(&self, row: CardRow) -> usize {
        let last = self.column_weights().len() - 1;
        self.card_row_columns
            .get(row.id())
            .copied()
            .unwrap_or(0)
            .min(last)
    }

    /// Assign a row to a column. Column 0 is the default, so assigning it
    /// removes the entry rather than storing a redundant zero.
    pub fn set_row_column(&mut self, row: CardRow, column: usize) {
        if column == 0 {
            self.card_row_columns.remove(row.id());
        } else {
            self.card_row_columns.insert(row.id().to_string(), column);
        }
    }

    /// One column's rows grouped into lines: each inner vec is one
    /// horizontal run. Order within the column follows `row_order`.
    ///
    /// Hidden rows are dropped BEFORE grouping, so hiding the row a merged
    /// row was attached to promotes it to its own line rather than leaving a
    /// dangling continuation. The same applies to rows moved to another
    /// column: "share line with the row above" chains only within a column.
    #[must_use]
    pub fn row_lines(&self, column: usize) -> Vec<Vec<CardRow>> {
        let mut lines: Vec<Vec<CardRow>> = Vec::new();
        for (row, shown) in self.ordered_rows() {
            if !shown || self.row_column(row) != column {
                continue;
            }
            // A merged row joins the line above only when `may_join` allows
            // it. This is the data-level guard: a config asking vitals to
            // join the RT strip self-heals to its own line instead of
            // rendering crushed.
            let joinable =
                self.row_merged(row) && lines.last().is_some_and(|line| row.may_join(line));
            match lines.last_mut() {
                Some(line) if joinable => line.push(row),
                _ => lines.push(vec![row]),
            }
        }
        lines
    }

    /// A row moved one place up or down, the whole order written out first
    /// so an empty `row_order` becomes the order it stood for.
    pub fn move_row(&mut self, row: CardRow, up: bool) {
        let mut order: Vec<CardRow> = self.ordered_rows().into_iter().map(|(r, _)| r).collect();
        let Some(idx) = order.iter().position(|r| *r == row) else {
            return;
        };
        let target = if up {
            idx.checked_sub(1)
        } else if idx + 1 < order.len() {
            Some(idx + 1)
        } else {
            None
        };
        if let Some(target) = target {
            order.swap(idx, target);
            self.row_order = order.into_iter().map(|r| r.id().to_string()).collect();
        }
    }
}

/// Text replacement rule for perception widget
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextReplacement {
    /// What is found: a regular expression when it holds any of a regular
    /// expression's marks, else the plain words.
    pub pattern: String,
    /// What it is replaced with; nothing removes it.
    pub replace: String,
}

/// Pre-compiled text replacement for runtime use.
/// Regex is compiled once at creation, not on every application.
#[derive(Debug, Clone)]
pub struct CompiledTextReplacement {
    /// Original pattern string (for literal matching or error fallback)
    pattern: String,
    /// Replacement text
    replace: String,
    /// Pre-compiled regex (None if pattern is literal or invalid regex)
    compiled_regex: Option<regex::Regex>,
}

impl CompiledTextReplacement {
    /// Compile a `TextReplacement` into a `CompiledTextReplacement`
    #[must_use]
    pub fn compile(replacement: &TextReplacement) -> Self {
        let pattern = replacement.pattern.as_str();
        let is_regex = pattern.contains('\\')
            || pattern.contains('^')
            || pattern.contains('$')
            || pattern.contains('.')
            || pattern.contains('*')
            || pattern.contains('+')
            || pattern.contains('?')
            || pattern.contains('(')
            || pattern.contains(')')
            || pattern.contains('[')
            || pattern.contains(']')
            || pattern.contains('{')
            || pattern.contains('}')
            || pattern.contains('|');

        let compiled_regex = if is_regex {
            // Not a pattern: matched as the words it is.
            regex::Regex::new(pattern).ok()
        } else {
            None
        };

        Self {
            pattern: replacement.pattern.clone(),
            replace: replacement.replace.clone(),
            compiled_regex,
        }
    }

    /// Apply this replacement to the given text
    #[must_use]
    pub fn apply(&self, text: &str) -> String {
        if let Some(ref re) = self.compiled_regex {
            re.replace_all(text, self.replace.as_str()).into_owned()
        } else {
            text.replace(&self.pattern, &self.replace)
        }
    }
}

/// Compile a slice of `TextReplacements` into `CompiledTextReplacements`.
/// Call this once at config load or when replacements change.
pub fn compile_text_replacements(replacements: &[TextReplacement]) -> Vec<CompiledTextReplacement> {
    replacements
        .iter()
        .map(CompiledTextReplacement::compile)
        .collect()
}

/// Apply pre-compiled text replacements (efficient - no regex compilation).
#[must_use]
pub fn apply_compiled_text_replacements(
    text: &str,
    replacements: &[CompiledTextReplacement],
) -> String {
    let mut result = text.to_string();
    for replacement in replacements {
        result = replacement.apply(&result);
    }
    result
}

/// Sort direction for perception entries
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum SortDirection {
    /// The lightest first: fading, then roisaen, other, indefinite, OM and
    /// percentage.
    #[serde(rename = "ascending")]
    Ascending,

    /// The heaviest first: percentage, then OM, indefinite, other, roisaen
    /// and fading.
    #[serde(rename = "descending")]
    #[default]
    Descending,
}

fn default_perception_stream() -> String {
    "percWindow".to_string()
}

fn default_perception_buffer_size() -> usize {
    100
}

/// Perception window widget specific data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PerceptionWidgetData {
    /// The stream its lines come from.
    #[serde(default = "default_perception_stream")]
    pub stream: String,

    /// The lines it keeps.
    #[serde(default = "default_perception_buffer_size")]
    pub buffer_size: usize,

    /// Which way it is sorted, by how long each effect lasts.
    #[serde(default)]
    pub sort_direction: SortDirection,

    /// Words found and replaced in each line.
    #[serde(default)]
    pub text_replacements: Vec<TextReplacement>,

    /// Whether spells are named by their short names.
    #[serde(default)]
    pub use_short_spell_names: bool,
}

/// `DragonRealms` experience widget data
/// Displays skill/experience components from `<component id='exp XXX'>` tags
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ExperienceWidgetData {
    /// Text alignment: "left", "center", or "right" (default: "left")
    #[serde(default = "default_experience_align")]
    pub align: String,
}

fn default_experience_align() -> String {
    "left".to_string()
}

/// GS4 Experience widget data (level + mind state + experience)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each shows or hides one part of the panel"
)]
pub struct GS4ExperienceWidgetData {
    /// Text alignment: "left", "center", or "right" (default: "left")
    #[serde(default = "default_experience_align")]
    pub align: String,
    /// Show level text (yourLvl label) - default true
    #[serde(default = "default_true")]
    pub show_level: bool,
    /// Show experience progress bar (nextLvlPB) - default true
    #[serde(default = "default_true")]
    pub show_exp_bar: bool,
    /// Show mind state progress bar - default true
    #[serde(default = "default_true")]
    pub show_mind_bar: bool,
    /// Show total absorbed experience line - default false (new data feed;
    /// off keeps existing layouts unchanged)
    #[serde(default)]
    pub show_total_exp: bool,
    /// Show total ascension experience line - default false
    #[serde(default)]
    pub show_ascension_exp: bool,
    /// Mind bar fill color (default: cyan)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mind_bar_color: Option<String>,
    /// Exp bar fill color (default: theme background for max-level users)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exp_bar_color: Option<String>,
}

/// Encumbrance widget data (progress bar + optional label)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct EncumbranceWidgetData {
    /// Text alignment: "left", "center", or "right" (default: "left")
    #[serde(default = "default_experience_align")]
    pub align: String,
    /// Show descriptive blurb text - default true
    #[serde(default = "default_true")]
    pub show_label: bool,
    /// Show the encumbrance level bar - default true
    #[serde(default = "default_true")]
    pub show_bar: bool,
    /// Bar color for light encumbrance (0-20) - default green
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_light: Option<String>,
    /// Bar color for moderate encumbrance (21-50) - default yellow
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_moderate: Option<String>,
    /// Bar color for heavy encumbrance (51-80) - default orange
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_heavy: Option<String>,
    /// Bar color for critical encumbrance (81-100) - default red
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_critical: Option<String>,
}

/// `MiniVitals` widget data (horizontal 4-bar layout)
/// Works with both GS4 (mana) and DR (concentration)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MiniVitalsWidgetData {
    /// Show numbers only (226/300 instead of "health 226/300") - default false
    #[serde(default)]
    pub numbers_only: bool,
    /// Show current value only (226 instead of 226/300) - default false
    #[serde(default)]
    pub current_only: bool,
    /// The bars in the order drawn, of `health`, `mana`, `stamina` and
    /// `spirit`; all four in that order when unset.
    #[serde(
        default = "default_minivitals_bar_order",
        skip_serializing_if = "is_default_bar_order"
    )]
    pub bar_order: Vec<String>,
    /// Health bar color (default: red)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_color: Option<String>,
    /// Mana bar color (default: blue)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_color: Option<String>,
    /// Stamina bar color (default: yellow)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamina_color: Option<String>,
    /// Spirit bar color (default: magenta)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spirit_color: Option<String>,
    /// Concentration bar color (default: cyan) - DR specific
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentration_color: Option<String>,
    /// Behind the part of each bar not filled; none, the window's background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depleted_color: Option<String>,
}

/// Betrayer widget data (blood pool progress bar + item list) - GS4 only
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BetrayerWidgetData {
    /// Show item list below progress bar (default: true)
    #[serde(default = "default_true")]
    pub show_items: bool,
    /// Progress bar color (default: dark red #8b0000)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_color: Option<String>,
}

/// A web view window's settings: the page a Lich script registered that it
/// shows, kept as the file has them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WebUiWidgetData {
    /// Page id, "script/page" (e.g. "creaturebar/main")
    #[serde(default)]
    pub page: String,
}

/// The vitals bars' order when a file gives none: health, mana, stamina,
/// spirit.
#[must_use]
pub fn default_minivitals_bar_order() -> Vec<String> {
    vec![
        "health".to_string(),
        "mana".to_string(),
        "stamina".to_string(),
        "spirit".to_string(),
    ]
}

fn is_default_bar_order(order: &Vec<String>) -> bool {
    *order == default_minivitals_bar_order()
}

#[cfg(test)]
mod dashboard_layout_tests {
    use super::*;

    #[test]
    fn parses_named_layouts() {
        assert_eq!(
            DashboardLayout::parse("horizontal"),
            DashboardLayout::Horizontal
        );
        assert_eq!(
            DashboardLayout::parse("VERTICAL"),
            DashboardLayout::Vertical
        );
        assert_eq!(DashboardLayout::parse("Flow"), DashboardLayout::Flow);
    }

    #[test]
    fn parses_grid_spec() {
        assert_eq!(
            DashboardLayout::parse("grid:2x3"),
            DashboardLayout::Grid { rows: 2, cols: 3 }
        );
    }

    #[test]
    fn unrecognized_and_bad_grid_fall_back_to_horizontal() {
        assert_eq!(
            DashboardLayout::parse("nonsense"),
            DashboardLayout::Horizontal
        );
        assert_eq!(
            DashboardLayout::parse("grid:0x3"),
            DashboardLayout::Horizontal
        );
        assert_eq!(
            DashboardLayout::parse("grid:2"),
            DashboardLayout::Horizontal
        );
    }

    #[test]
    fn cell_count_collapses_stack_groups() {
        let ind = |id: &str, stack: &str| DashboardIndicatorDef {
            id: id.to_string(),
            icon: String::new(),
            colors: Vec::new(),
            stack: stack.to_string(),
        };
        let data = DashboardWidgetData {
            layout: "grid:2x3".to_string(),
            spacing: 0,
            hide_inactive: true,
            indicators: vec![
                ind("BLEEDING", "affliction"),
                ind("POISONED", "affliction"),
                ind("DISEASED", "affliction"),
                ind("STUNNED", ""),
                ind("WEBBED", ""),
            ],
        };
        // Three afflictions collapse to one cell; two singletons = 3 cells.
        assert_eq!(data.cell_count(), 3);
    }
}

#[cfg(test)]
mod time_format_tests {
    use super::*;

    /// Each way of writing a time left, from an hour and under.
    #[test]
    fn a_time_left_is_written_each_way() {
        let (long, short) = (2 * 3600 + 39 * 60 + 12, 2 * 60 + 39);
        assert_eq!(TimeFormat::Vellum.left(long), "[02:39]");
        assert_eq!(TimeFormat::Vellum.left(short), "[02:39]");
        assert_eq!(TimeFormat::Units.left(long), "[2h39]");
        assert_eq!(TimeFormat::Units.left(short), "[2m39]");
        assert_eq!(TimeFormat::Clock.left(long), "2:39:12");
        assert_eq!(TimeFormat::Clock.left(short), "2:39");
    }

    /// An effects window reads its choice, the default when it has none.
    #[test]
    fn an_effects_window_keeps_its_choice() {
        let data: ActiveEffectsWidgetData = toml::from_str(
            "category = \"Buffs\"
time_format = \"units\"",
        )
        .expect("reads");
        assert_eq!(data.time_format, TimeFormat::Units);
        let plain: ActiveEffectsWidgetData = toml::from_str("category = \"Buffs\"").expect("reads");
        assert_eq!(plain.time_format, TimeFormat::Vellum);
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::*;

    // A minimal WindowBase TOML: only name (everything else defaults).
    fn parse_base(extra: &str) -> WindowBase {
        let toml = format!("name = \"w\"\n{extra}");
        toml::from_str(&toml).expect("valid WindowBase toml")
    }

    #[test]
    fn legacy_visible_bool_still_loads() {
        // Existing layout.toml files carry `visible = true|false`.
        assert_eq!(
            parse_base("visible = true").visibility,
            WindowVisibility::Shown
        );
        assert_eq!(
            parse_base("visible = false").visibility,
            WindowVisibility::Hidden
        );
        // Absent → default Shown.
        assert_eq!(parse_base("").visibility, WindowVisibility::Shown);
    }

    #[test]
    fn new_visibility_string_loads_and_roundtrips() {
        assert_eq!(
            parse_base("visibility = \"hidden\"").visibility,
            WindowVisibility::Hidden
        );
        assert_eq!(
            parse_base("visibility = \"shown\"").visibility,
            WindowVisibility::Shown
        );
        // Round-trip through TOML preserves it.
        let mut base = parse_base("");
        base.visibility = WindowVisibility::Hidden;
        let s = toml::to_string(&base).unwrap();
        assert!(s.contains("visibility = \"hidden\""), "serialized: {s}");
        assert_eq!(
            toml::from_str::<WindowBase>(&s).unwrap().visibility,
            WindowVisibility::Hidden
        );
    }

    #[test]
    fn visibility_semantics() {
        assert!(WindowVisibility::Shown.is_shown());
        assert!(WindowVisibility::Ephemeral.is_shown());
        assert!(!WindowVisibility::Hidden.is_shown());
        // Hidden is the ONLY state that blocks the game from auto-spawning.
        assert!(WindowVisibility::Shown.allows_autospawn());
        assert!(WindowVisibility::Ephemeral.allows_autospawn());
        assert!(!WindowVisibility::Hidden.allows_autospawn());
        // Ephemeral is the only non-persistent state.
        assert!(WindowVisibility::Shown.is_persistent());
        assert!(WindowVisibility::Hidden.is_persistent());
        assert!(!WindowVisibility::Ephemeral.is_persistent());
    }

    #[test]
    fn binding_roundtrips_and_is_omitted_when_none() {
        let base = parse_base("binding = { kind = \"dialog\", id = \"expr\" }");
        assert_eq!(
            base.binding,
            Some(WindowBinding::Dialog("expr".to_string()))
        );
        assert_eq!(base.binding.as_ref().unwrap().id(), "expr");
        // None binding is skip-serialized (keeps layout.toml clean).
        let none = parse_base("");
        assert!(none.binding.is_none());
        assert!(!toml::to_string(&none).unwrap().contains("binding"));
    }
}

#[cfg(test)]
mod multiaccount_row_tests {
    use super::*;
    use CardRow as R;

    #[test]
    fn an_empty_order_yields_every_row_in_default_order() {
        let data = MultiAccountWidgetData::default();
        let rows: Vec<R> = data.ordered_rows().into_iter().map(|(r, _)| r).collect();
        assert_eq!(rows, R::ALL);
    }

    #[test]
    fn a_partial_order_keeps_unlisted_rows() {
        // Omitting a row must not hide it -- the checkbox is what hides.
        let data = MultiAccountWidgetData {
            row_order: vec!["injuries".to_string(), "vitals".to_string()],
            ..MultiAccountWidgetData::default()
        };
        let rows: Vec<R> = data.ordered_rows().into_iter().map(|(r, _)| r).collect();
        assert_eq!(&rows[..2], &[R::Injuries, R::Vitals]);
        assert_eq!(
            rows.len(),
            R::ALL.len(),
            "every row still present: {rows:?}"
        );
    }

    #[test]
    fn unknown_row_names_are_dropped() {
        // A stale config naming a row that no longer exists must not add a
        // phantom entry the editor would render blank.
        let data = MultiAccountWidgetData {
            row_order: vec!["nonsense".to_string(), "injuries".to_string()],
            ..MultiAccountWidgetData::default()
        };
        let rows: Vec<R> = data.ordered_rows().into_iter().map(|(r, _)| r).collect();
        assert_eq!(rows[0], R::Injuries);
        assert_eq!(rows.len(), R::ALL.len());
    }

    #[test]
    fn every_row_round_trips_through_its_id() {
        // The wire/TOML representation stays strings; the enum must map onto
        // them losslessly or a saved order comes back rearranged.
        for row in R::ALL {
            assert_eq!(R::from_id(row.id()), Some(row));
        }
        assert_eq!(R::from_id("not_a_row"), None);
    }

    #[test]
    fn moving_a_row_materializes_the_full_order() {
        // Starting from an empty (implied) order, one move must write the
        // whole list, or later moves would shift against a different list.
        let mut data = MultiAccountWidgetData::default();
        assert!(data.row_order.is_empty());
        let idx = R::ALL.iter().position(|r| *r == R::Vitals).expect("vitals");
        let above = R::ALL[idx - 1];

        data.move_row(R::Vitals, true);
        assert_eq!(data.row_order.len(), R::ALL.len());
        assert_eq!(data.row_order[idx - 1], R::Vitals.id(), "moved up one");
        assert_eq!(data.row_order[idx], above.id(), "displaced its neighbour");
    }

    #[test]
    fn moving_past_an_edge_is_a_no_op() {
        let mut data = MultiAccountWidgetData::default();
        data.move_row(R::Rt, true);
        let first: Vec<R> = data.ordered_rows().into_iter().map(|(r, _)| r).collect();
        assert_eq!(first[0], R::Rt, "already first, stays first");

        data.move_row(R::Injuries, false);
        let last: Vec<R> = data.ordered_rows().into_iter().map(|(r, _)| r).collect();
        assert_eq!(
            last[last.len() - 1],
            R::Injuries,
            "already last, stays last"
        );
    }

    #[test]
    fn rt_shares_a_line_with_status_by_default() {
        // Both are short -- one label and a strip of icons -- so a full line
        // each is wasted space on an already narrow card.
        let data = MultiAccountWidgetData::default();
        let lines = data.row_lines(0);
        assert_eq!(lines[0], vec![R::Rt, R::Status], "{lines:?}");
    }

    #[test]
    fn hiding_the_row_above_promotes_a_merged_row_to_its_own_line() {
        // Otherwise "status" would dangle as a continuation of a line that
        // is no longer drawn.
        let mut data = MultiAccountWidgetData::default();
        data.set_row_shown(R::Rt, false);
        let lines = data.row_lines(0);
        assert_eq!(lines[0], vec![R::Status], "{lines:?}");
    }

    #[test]
    fn the_first_row_never_renders_merged_but_keeps_its_flag() {
        // The first row is drawn on its own line, but its flag is kept for
        // when it moves down.
        let mut data = MultiAccountWidgetData::default();
        data.set_row_merged(R::Status, true);
        data.row_order = vec!["status".to_string()];
        assert!(
            !data.row_merged(R::Status),
            "first row cannot render merged"
        );
        assert!(
            data.row_merge_flag(R::Status),
            "the stored flag survives being first"
        );
        // Move it back down: the pairing resumes without re-configuring.
        data.row_order = vec!["rt".to_string(), "status".to_string()];
        assert!(data.row_merged(R::Status));
    }

    #[test]
    fn merging_round_trips_and_hidden_rows_never_appear() {
        let mut data = MultiAccountWidgetData::default();
        data.set_row_merged(R::Mind, true);
        assert!(data.row_merged(R::Mind));
        data.set_row_merged(R::Mind, false);
        assert!(!data.row_merged(R::Mind));

        data.set_row_shown(R::Injuries, false);
        let flat: Vec<R> = data.row_lines(0).into_iter().flatten().collect();
        assert!(!flat.contains(&R::Injuries));
    }

    /// Big rows (vitals, doll) never squeeze onto a shared horizontal
    /// strip -- putting things beside them is what card columns are for.
    #[test]
    fn big_rows_never_join_a_shared_line() {
        // Vitals asked to join a compact line self-heals to its own.
        let mut data = MultiAccountWidgetData::default();
        data.set_row_merged(R::Vitals, true); // above it: rt + status
        let lines = data.row_lines(0);
        assert!(
            lines.iter().any(|line| line == &vec![R::Vitals]),
            "vitals must not join the RT line: {lines:?}"
        );

        // Same for the doll, even directly under the vitals.
        data.row_order = vec!["vitals".to_string(), "injuries".to_string()];
        data.set_row_merged(R::Injuries, true);
        let lines = data.row_lines(0);
        assert!(
            lines.iter().any(|line| line == &vec![R::Injuries]),
            "the doll always gets its own line: {lines:?}"
        );

        // Compact rows still mix freely.
        data.set_row_shown(R::Mind, true);
        data.set_row_shown(R::Stance, true);
        data.set_row_merged(R::Stance, true);
        assert!(data.row_merged(R::Stance));
    }

    /// Card columns: rows land in their assigned column, assignments to a
    /// removed column clamp to the last one, and weights are sanitized.
    #[test]
    fn rows_split_across_card_columns() {
        let mut data = MultiAccountWidgetData {
            card_column_weights: vec![1.0, 1.4],
            ..MultiAccountWidgetData::default()
        };
        data.set_row_column(R::Injuries, 1);
        data.set_row_column(R::Vitals, 1);

        let col0: Vec<R> = data.row_lines(0).into_iter().flatten().collect();
        let col1: Vec<R> = data.row_lines(1).into_iter().flatten().collect();
        assert!(!col0.contains(&R::Injuries) && !col0.contains(&R::Vitals));
        assert_eq!(
            col1,
            vec![R::Vitals, R::Injuries],
            "column order follows row_order"
        );

        // Line sharing chains only within a column: rt+status stay paired
        // in column 0 regardless of what moved to column 1.
        assert_eq!(data.row_lines(0)[0], vec![R::Rt, R::Status]);

        // Shrinking to one column strands no rows -- assignments clamp.
        data.card_column_weights = vec![1.0];
        let all: Vec<R> = data.row_lines(0).into_iter().flatten().collect();
        assert!(all.contains(&R::Injuries) && all.contains(&R::Vitals));

        // Garbage weights degrade to usable columns instead of vanishing.
        data.card_column_weights = vec![0.0, f32::NAN, -2.0];
        assert_eq!(data.column_weights(), vec![1.0, 1.0, 1.0]);
        data.card_column_weights = Vec::new();
        assert_eq!(data.column_weights(), vec![1.0]);
    }

    /// Column assignment round-trips, and column 0 is stored implicitly.
    #[test]
    fn row_column_round_trips_and_zero_is_implicit() {
        let mut data = MultiAccountWidgetData {
            card_column_weights: vec![1.0, 1.0],
            ..MultiAccountWidgetData::default()
        };
        assert_eq!(data.row_column(R::Mind), 0, "unlisted rows sit in column 0");
        data.set_row_column(R::Mind, 1);
        assert_eq!(data.row_column(R::Mind), 1);
        data.set_row_column(R::Mind, 0);
        assert_eq!(data.row_column(R::Mind), 0);
        assert!(
            data.card_row_columns.is_empty(),
            "column 0 stores no entry: {:?}",
            data.card_row_columns
        );
    }

    #[test]
    fn row_visibility_round_trips_through_the_helpers() {
        let mut data = MultiAccountWidgetData::default();
        assert!(data.row_shown(R::Vitals));
        data.set_row_shown(R::Vitals, false);
        assert!(!data.row_shown(R::Vitals));
        assert!(!data.show_vitals, "the helper writes the real field");
    }
}

/// Hydra's own: one of the widgets Vellum has none of, by its name in
/// Hydra's catalogue (`hydra_ui::widget::Widget`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HydraWidgetData {
    /// The widget.
    pub widget: hydra_ui::widget::Widget,
}

/// Hydra's own: one window holding several, each in a cell placed from the
/// window's inside top left, so pieces that belong together share one frame
/// and never lie over one another.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CustomWidgetData {
    /// Its cells: each a window of any kind, its `row` and `col` counted
    /// from the inside's top left.
    #[serde(default)]
    pub cells: Vec<super::WindowDef>,
}
