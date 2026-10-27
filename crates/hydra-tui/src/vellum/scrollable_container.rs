//! Generic scrollable list container for windows such as hands/effects.
//!
//! Provides ordering, optional alternate text, and per-row progress bars, which
//! makes it a handy building block for several specialized widgets.

use super::progress_bar::ProgressBar;
use crate::vellum::support;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Color,
    widgets::{Block, Borders, Clear, Widget as RatatuiWidget},
};
use std::collections::HashMap;

/// One row of the list: a bar with words on it.
#[derive(Clone)]
pub struct ScrollableItem {
    /// The words on the bar.
    pub text: String,
    /// Other words for it, shown instead when the list is switched to them:
    /// a spell's number for its name.
    pub alternate_text: Option<String>,
    /// How full the bar is.
    pub value: u32,
    /// The bar's most.
    pub max: u32,
    /// Words held at the bar's right edge: `[12:34]`.
    pub suffix: Option<String>,
    /// The bar's colour, `#rrggbb`.
    pub color: Option<String>,
    /// The words' colour, `#rrggbb`.
    pub text_color: Option<String>,
}

/// A list of bars, scrolled: each row a bar with words on it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one of the list's own switches"
)]
pub struct ScrollableContainer {
    label: String,
    items: HashMap<String, ScrollableItem>,
    item_order: Vec<String>,
    scroll_offset: usize,
    visible_count: Option<usize>, // None = use full available height
    last_available_height: usize, // Track last render height for scrolling
    show_alternate_text: bool,    // Toggle between text and alternate_text
    show_border: bool,
    border_style: Option<String>,
    border_color: Option<Color>,
    border_sides: crate::vellum::data::BorderSides, // Which borders to show
    bar_color: String,
    transparent_background: bool,
    text_color: Option<String>,
    background_color_hex: Option<String>,
    background_color: Option<Color>,
    show_values: bool,
    show_percentage: bool,
    /// Highlight engine for pattern matching and styling
    highlight_engine: crate::vellum::support::HighlightEngine,
}

impl ScrollableContainer {
    /// A list titled `label`, empty.
    #[must_use]
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_string(),
            items: HashMap::new(),
            item_order: Vec::new(),
            scroll_offset: 0,
            visible_count: None,        // Default to using full available height
            last_available_height: 10,  // Default assumption
            show_alternate_text: false, // Default to showing primary text
            show_border: true,
            border_style: None,
            border_color: None,
            border_sides: crate::vellum::data::BorderSides::default(), // Default: all borders
            bar_color: "#808080".to_string(),
            transparent_background: false,
            text_color: None,
            background_color_hex: None,
            background_color: None,
            show_values: false,
            show_percentage: false,
            highlight_engine: crate::vellum::support::HighlightEngine::empty(),
        }
    }

    /// Set highlight patterns for this container (only recompiles if changed)
    pub fn set_highlights(&mut self, highlights: Vec<crate::vellum::data::HighlightPattern>) {
        self.highlight_engine.update_if_changed(highlights);
    }

    /// Set whether text replacement is enabled for highlights
    pub fn set_replace_enabled(&mut self, enabled: bool) {
        self.highlight_engine.set_replace_enabled(enabled);
    }

    fn max_scroll_offset(&self) -> usize {
        if self.item_order.is_empty() {
            return 0;
        }

        let visible = self
            .visible_count
            .unwrap_or(self.last_available_height)
            .max(1);
        self.item_order.len().saturating_sub(visible)
    }

    /// It scrolled back by `amount` lines.
    pub fn scroll_up(&mut self, amount: usize) {
        self.scroll_offset = self.scroll_offset.saturating_sub(amount);
    }

    /// It scrolled forward by `amount` lines.
    pub fn scroll_down(&mut self, amount: usize) {
        let max_scroll = self.max_scroll_offset();
        self.scroll_offset = self.scroll_offset.saturating_add(amount).min(max_scroll);
    }

    /// How far it is scrolled back, in rows.
    #[must_use]
    pub fn scroll_position(&self) -> usize {
        self.scroll_offset
    }

    /// It scrolled back to `desired_offset` rows, no further than it goes.
    pub fn restore_scroll_position(&mut self, desired_offset: usize) {
        if self.item_order.is_empty() {
            self.scroll_offset = 0;
            return;
        }

        let max_scroll = self.max_scroll_offset();
        self.scroll_offset = desired_offset.min(max_scroll);
    }

    /// An item added under `id`, or the item there replaced.
    pub fn add_or_update_item(&mut self, id: String, item: ScrollableItem) {
        // Add to order list if new
        if !self.items.contains_key(&id) {
            self.item_order.push(id.clone());
        }

        self.items.insert(id, item);
    }

    /// Everything in it taken away.
    pub fn clear(&mut self) {
        self.items.clear();
        self.item_order.clear();
        self.scroll_offset = 0;
    }

    /// Whether its border is drawn, and its style and colour.
    pub fn set_border_config(
        &mut self,
        show_border: bool,
        border_style: Option<String>,
        border_color: Option<String>,
    ) {
        self.show_border = show_border;
        self.border_style = border_style;
        self.border_color = border_color.and_then(|c| Self::parse_color(&c));
    }

    /// Which of its border's edges are drawn.
    pub fn set_border_sides(&mut self, border_sides: crate::vellum::data::BorderSides) {
        self.border_sides = border_sides;
    }

    /// Its title.
    pub fn set_title(&mut self, title: String) {
        self.label = title;
    }

    /// Whether what is behind it shows through.
    pub fn set_transparent_background(&mut self, transparent: bool) {
        self.transparent_background = transparent;
    }

    /// Its text's colour, `#rrggbb`.
    pub fn set_text_color(&mut self, color: Option<String>) {
        self.text_color = color;
    }

    /// The colour behind it, `#rrggbb`.
    pub fn set_background_color(&mut self, color: Option<String>) {
        let normalized = color.and_then(|value| {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() || trimmed == "-" {
                None
            } else {
                Some(trimmed)
            }
        });

        self.background_color_hex.clone_from(&normalized);
        self.background_color = normalized
            .as_ref()
            .and_then(|value| Self::parse_color(value));
    }

    /// Whether each bar's numbers are shown, and whether as a percent.
    pub fn set_display_options(&mut self, show_values: bool, show_percentage: bool) {
        self.show_values = show_values;
        self.show_percentage = show_percentage;
    }

    /// Parse a hex color string to ratatui Color
    fn parse_color(hex: &str) -> Option<Color> {
        // Use centralized mode-aware color parser
        crate::vellum::support::parse_color_to_ratatui(hex)
    }

    /// It drawn into `area`.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer) {
        if area.width < 3 || area.height < 1 {
            return;
        }

        // Clear the area to prevent bleed-through from windows behind
        Clear.render(area, buf);

        if !self.transparent_background
            && let Some(bg_color) = self.background_color
        {
            crate::vellum::support::paint(area, buf, bg_color);
        }

        // Determine which borders to show
        let borders = if self.show_border {
            support::to_ratatui_borders(&self.border_sides)
        } else {
            Borders::NONE
        };

        // The window's border colour, set from its settings; else the
        // terminal's own.
        let border_color = self.border_color.unwrap_or(Color::Reset);

        let inner_area: Rect;

        if self.show_border {
            // Use Block widget for borders
            let mut block = Block::default().borders(borders);

            if let Some(ref style) = self.border_style {
                block = block.border_type(crate::chrome::border_type(style));
            }

            block = block.border_style(ratatui::style::Style::default().fg(border_color));
            // Only set title if label is non-empty (avoids empty title affecting layout)
            if !self.label.is_empty() {
                block = block.title(self.label.as_str());
            }

            inner_area = block.inner(area);
            block.render(area, buf);
        } else {
            inner_area = area;
        }

        if inner_area.width == 0 || inner_area.height == 0 {
            return;
        }

        // Calculate how many items we can display
        let available_height = inner_area.height as usize;
        self.last_available_height = available_height; // Store for scroll calculations
        let display_count = self
            .visible_count
            .unwrap_or(available_height)
            .min(available_height);

        let max_scroll = self.max_scroll_offset();
        if self.scroll_offset > max_scroll {
            self.scroll_offset = max_scroll;
        }

        // Get the slice of items to display
        let start_idx = self.scroll_offset;
        let end_idx = (start_idx + display_count).min(self.item_order.len());

        // Render each visible item as a progress bar
        for (i, item_id) in self.item_order[start_idx..end_idx].iter().enumerate() {
            if let Some(item) = self.items.get(item_id) {
                // Choose which text to display (primary or alternate)
                let source_text = if self.show_alternate_text {
                    item.alternate_text.as_ref().unwrap_or(&item.text)
                } else {
                    &item.text
                };

                let display_text = with_suffix(
                    source_text,
                    item.suffix.as_deref(),
                    inner_area.width as usize,
                );

                // Create a progress bar for this item
                let mut pb = ProgressBar::new("");
                pb.set_value_with_text(item.value, item.max, Some(display_text));
                pb.set_text_align_left(true);

                // Use item-specific color if provided, otherwise default bar color
                let bar_fill = item.color.clone().or_else(|| Some(self.bar_color.clone()));
                pb.set_colors(bar_fill, None);
                if self.transparent_background {
                    pb.set_background_color(None);
                } else {
                    pb.set_background_color(self.background_color_hex.clone());
                }

                // Check for highlight match on the item text
                let highlight_color = self.highlight_engine.get_first_match_color(source_text);

                let row_text_color = highlight_color
                    .or_else(|| item.text_color.clone())
                    .or_else(|| self.text_color.clone());

                pb.set_text_color(row_text_color);

                pb.set_transparent_background(self.transparent_background);
                pb.set_border_config(
                    false,
                    None,
                    None,
                    crate::vellum::data::BorderSides {
                        top: false,
                        bottom: false,
                        left: false,
                        right: false,
                    },
                ); // No borders on individual items

                // Calculate the area for this item (single row)
                let item_area = Rect {
                    x: inner_area.x,
                    y: inner_area.y + u16::try_from(i).unwrap_or(u16::MAX),
                    width: inner_area.width,
                    height: 1,
                };

                pb.render(item_area, buf);
            }
        }
    }

    /// Convert mouse position to text coordinates
    #[must_use]
    pub fn mouse_to_text_coords(
        &self,
        mouse_col: u16,
        mouse_row: u16,
        window_rect: Rect,
    ) -> Option<(usize, usize)> {
        let border_offset = u16::from(self.show_border);

        // Bounds check within content area
        if mouse_col < window_rect.x + border_offset
            || mouse_col >= window_rect.x + window_rect.width - border_offset
            || mouse_row < window_rect.y + border_offset
            || mouse_row >= window_rect.y + window_rect.height - border_offset
        {
            return None;
        }

        let line_idx = self.scroll_offset + (mouse_row - window_rect.y - border_offset) as usize;
        let col_offset = (mouse_col - window_rect.x - border_offset) as usize;

        Some((line_idx, col_offset))
    }

    /// Extract text from a selection range
    #[must_use]
    pub fn extract_selection_text(
        &self,
        start_line: usize,
        start_col: usize,
        end_line: usize,
        end_col: usize,
    ) -> String {
        let mut result = String::new();

        for line_idx in start_line..=end_line.min(self.item_order.len().saturating_sub(1)) {
            if line_idx >= self.item_order.len() {
                break;
            }

            let item_id = &self.item_order[line_idx];
            let Some(item) = self.items.get(item_id) else {
                continue;
            };

            let line_text = if self.show_alternate_text {
                item.alternate_text.as_deref().unwrap_or(&item.text)
            } else {
                &item.text
            };
            let line_len = line_text.chars().count();

            if start_line == end_line {
                // Single line selection
                let start = start_col.min(line_len);
                let end = end_col.min(line_len);
                if start < end {
                    result.push_str(
                        &line_text
                            .chars()
                            .skip(start)
                            .take(end - start)
                            .collect::<String>(),
                    );
                }
            } else if line_idx == start_line {
                // First line of multi-line selection
                let start = start_col.min(line_len);
                result.push_str(&line_text.chars().skip(start).collect::<String>());
                result.push('\n');
            } else if line_idx == end_line {
                // Last line of multi-line selection
                let end = end_col.min(line_len);
                result.push_str(&line_text.chars().take(end).collect::<String>());
            } else {
                // Middle lines - take all
                result.push_str(line_text);
                result.push('\n');
            }
        }

        result
    }
}

/// `text` with `suffix` held at the right edge of `width` columns: the text
/// cut short to leave a space before the suffix, and the suffix itself cut
/// when even it does not fit.
fn with_suffix(text: &str, suffix: Option<&str>, width: usize) -> String {
    let Some(suffix) = suffix else {
        return text.to_owned();
    };
    let suffix_len = suffix.chars().count();
    if width <= suffix_len + 1 {
        return suffix.chars().take(width).collect();
    }
    let room = width - suffix_len - 1;
    let shown: String = text.chars().take(room).collect();
    let padding = width - shown.chars().count() - suffix_len;
    format!("{shown}{}{suffix}", " ".repeat(padding))
}
