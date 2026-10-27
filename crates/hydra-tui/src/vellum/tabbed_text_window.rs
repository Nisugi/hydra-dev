//! Multi-tab wrapper around `TextWindow` for stream multiplexing.
//!
//! Handles unread counts, tab bar placement, and themed chrome while delegating
//! actual text rendering to the existing `TextWindow`.

use super::text_window::{Drawn, TextWindow};
use crate::chrome::TitlePosition;
use crate::vellum::support::AppTheme;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::Block,
};
use std::time::Duration;

/// Where the tabs sit.
#[derive(Clone, Debug, PartialEq)]
pub enum TabBarPosition {
    /// Above the lines.
    Top,
    /// Below the lines.
    Bottom,
}

impl TabBarPosition {
    pub(crate) fn from_str(value: &str) -> Self {
        match value.to_lowercase().as_str() {
            "bottom" => Self::Bottom,
            _ => Self::Top,
        }
    }
}

struct TabInfo {
    name: String,
    window: TextWindow,
    has_unread: bool,
    unread_count: usize,
    ignore_activity: bool,
}

/// Several streams in one window, one shown at a time under tabs named for
/// them, a tab with lines not yet seen marked.
pub struct TabbedTextWindow {
    tabs: Vec<TabInfo>,
    active_tab_index: usize,
    tab_bar_position: TabBarPosition,
    show_border: bool,
    border_style: Option<String>,
    border_color: Option<String>,
    border_sides: crate::layout::vellum_schema::BorderSides,
    title: String,
    transparent_background: bool,
    background_color: Option<String>,
    content_text_color: Option<String>,
    tab_active_color: Option<String>,
    tab_inactive_color: Option<String>,
    tab_unread_color: Option<String>,
    tab_unread_prefix: String,
    show_tab_separator: bool,
    title_position: TitlePosition,
}

impl TabbedTextWindow {
    /// A window titled `title` with no tabs yet, its tabs where `tab_bar_position`
    /// says.
    #[must_use]
    pub fn new(title: &str, tab_bar_position: TabBarPosition) -> Self {
        Self {
            tabs: Vec::new(),
            active_tab_index: 0,
            tab_bar_position,
            show_border: true,
            border_style: Some("single".to_string()),
            border_color: Some("#808080".to_string()),
            border_sides: crate::layout::vellum_schema::BorderSides::default(),
            title: title.to_string(),
            transparent_background: false,
            background_color: None,
            content_text_color: None,
            tab_active_color: Some("#FFFF00".to_string()), // Yellow
            tab_inactive_color: Some("#808080".to_string()), // Gray
            tab_unread_color: Some("#FFFFFF".to_string()), // White
            tab_unread_prefix: "* ".to_string(),
            show_tab_separator: false,
            title_position: TitlePosition::TopLeft,
        }
    }

    /// A window with `tabs` already added: each tab's name, whether its lines
    /// show their time, and whether it never marks lines as not yet seen.
    #[must_use]
    pub fn with_tabs(
        title: &str,
        tabs: Vec<(String, bool, bool)>,
        max_lines_per_tab: usize,
    ) -> Self {
        let mut window = Self::new(title, TabBarPosition::Top);
        for (name, show_timestamps, ignore_activity) in tabs {
            window.add_tab(name, max_lines_per_tab, show_timestamps, ignore_activity);
        }
        window
    }

    /// Where the tabs sit.
    pub fn set_tab_bar_position(&mut self, position: TabBarPosition) {
        self.tab_bar_position = position;
    }

    /// The shown tab's colour, the others', and that of a tab with lines not
    /// yet seen, each `#rrggbb`.
    pub fn set_tab_colors(
        &mut self,
        active: Option<String>,
        inactive: Option<String>,
        unread: Option<String>,
    ) {
        self.tab_active_color = active;
        self.tab_inactive_color = inactive;
        self.tab_unread_color = unread;
    }

    /// The mark before a tab with lines not yet seen.
    pub fn set_unread_prefix(&mut self, prefix: String) {
        self.tab_unread_prefix = prefix;
    }

    /// Where the title sits on the border.
    pub fn set_title_position(&mut self, position: TitlePosition) {
        self.title_position = position;
    }
    /// The window's title.
    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    /// Whether a line separates the tabs from the lines.
    pub fn set_tab_separator(&mut self, show: bool) {
        self.show_tab_separator = show;
    }

    /// Check if tab separator is shown (needed for click detection)
    #[must_use]
    pub fn has_tab_separator(&self) -> bool {
        self.show_tab_separator
    }

    /// Where each tab's lines sit in the window, as `ContentAlign` names it.
    pub fn set_content_align(&mut self, align: Option<&str>) {
        for tab in &mut self.tabs {
            tab.window.set_content_align(align.map(str::to_owned));
        }
    }

    /// Whether the tab at `index` never marks lines as not yet seen; when it
    /// never does, its marks are cleared.
    pub fn set_tab_ignore_activity(&mut self, index: usize, ignore: bool) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.ignore_activity = ignore;
            if ignore {
                tab.has_unread = false;
                tab.unread_count = 0;
            }
        }
    }

    /// Handle a mouse click; returns true if it activated a tab.
    pub fn handle_mouse_click(
        &mut self,
        window_rect: ratatui::layout::Rect,
        mouse_col: u16,
        mouse_row: u16,
    ) -> bool {
        let tab_bar = self.tab_bar_rect(window_rect);
        if mouse_col < tab_bar.x || mouse_col >= tab_bar.x + tab_bar.width || mouse_row != tab_bar.y
        {
            return false;
        }

        if let Some(idx) = self.get_tab_at_position(mouse_col, tab_bar) {
            self.switch_to_tab(idx);
            return true;
        }

        false
    }

    /// A tab added, its lines kept to `max_lines`.
    pub fn add_tab(
        &mut self,
        name: String,
        max_lines: usize,
        show_timestamps: bool,
        ignore_activity: bool,
    ) {
        let mut window = TextWindow::new(&name, max_lines);
        window.set_show_timestamps(show_timestamps);
        window.set_border_config(false, None, None); // Tabs don't have their own borders
        // Hide per-tab title; the tab bar already shows the tab label
        window.set_title(String::new());
        window.set_background_color(self.background_color.clone());
        window.set_text_color(self.content_text_color.clone());

        self.tabs.push(TabInfo {
            name,
            window,
            has_unread: false,
            unread_count: 0,
            ignore_activity,
        });
    }

    /// The tab named `name` removed: whether there was one.
    pub fn remove_tab(&mut self, name: &str) -> bool {
        // Can't remove the last tab
        if self.tabs.len() <= 1 {
            return false;
        }

        if let Some(idx) = self.tabs.iter().position(|t| t.name == name) {
            self.tabs.remove(idx);

            // Adjust active index if needed
            if self.active_tab_index >= self.tabs.len() {
                self.active_tab_index = self.tabs.len().saturating_sub(1);
            }
            true
        } else {
            false
        }
    }

    /// The tab named `old_name` renamed: whether there was one.
    pub fn rename_tab(&mut self, old_name: &str, new_name: String) -> bool {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.name == old_name) {
            tab.name = new_name;
            true
        } else {
            false
        }
    }

    /// The tab at `index` shown, its lines now seen.
    pub fn switch_to_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_tab_index = index;
            // Clear unread status
            if let Some(tab) = self.tabs.get_mut(index) {
                tab.has_unread = false;
                tab.unread_count = 0;
            }
        }
    }

    /// The tab named `name` shown.
    pub fn switch_to_tab_by_name(&mut self, name: &str) {
        if let Some(idx) = self.tabs.iter().position(|t| t.name == name) {
            self.switch_to_tab(idx);
        }
    }

    /// The tabs' names, in order.
    #[must_use]
    pub fn get_tab_names(&self) -> Vec<String> {
        self.tabs.iter().map(|t| t.name.clone()).collect()
    }

    /// The text window of the tab at `index`.
    pub fn get_tab_window_mut(&mut self, index: usize) -> Option<&mut TextWindow> {
        self.tabs.get_mut(index).map(|ti| &mut ti.window)
    }

    /// Drain wrap timing samples across all tabs for performance stats
    pub fn take_wrap_samples(&mut self) -> Vec<Duration> {
        let mut samples = Vec::new();
        for tab in &mut self.tabs {
            samples.extend(tab.window.take_wrap_samples());
        }
        samples
    }

    /// Switch to the next tab (wraps around to first tab)
    pub fn next_tab(&mut self) {
        if !self.tabs.is_empty() {
            let next_index = (self.active_tab_index + 1) % self.tabs.len();
            self.switch_to_tab(next_index);
        }
    }

    /// Switch to the previous tab (wraps around to last tab)
    pub fn prev_tab(&mut self) {
        if !self.tabs.is_empty() {
            let prev_index = if self.active_tab_index == 0 {
                self.tabs.len() - 1
            } else {
                self.active_tab_index - 1
            };
            self.switch_to_tab(prev_index);
        }
    }

    /// Switch to the next tab with unread messages
    /// Returns true if found and switched, false if no unread tabs
    pub fn next_tab_with_unread(&mut self) -> bool {
        if self.tabs.is_empty() {
            return false;
        }

        // Search for next unread tab starting from current position
        let start_index = (self.active_tab_index + 1) % self.tabs.len();

        // First pass: from current+1 to end
        for i in start_index..self.tabs.len() {
            if self.tabs[i].has_unread {
                self.switch_to_tab(i);
                return true;
            }
        }

        // Second pass: from beginning to current (wrap around)
        for i in 0..start_index {
            if self.tabs[i].has_unread {
                self.switch_to_tab(i);
                return true;
            }
        }

        false
    }

    /// Get current active tab index
    #[must_use]
    pub fn get_active_tab_index(&self) -> usize {
        self.active_tab_index
    }

    /// Convert mouse position to text coordinates (delegated to active tab)
    /// Returns None if position is outside content area
    #[must_use]
    pub fn mouse_to_text_coords(
        &self,
        mouse_col: u16,
        mouse_row: u16,
        window_rect: Rect,
    ) -> Option<(usize, usize)> {
        let active_tab = self.tabs.get(self.active_tab_index)?;

        // Account for tab bar height, border, and separator
        let border_offset = u16::from(self.show_border);
        let tab_bar_height = 1;
        let separator_offset: u16 = u16::from(self.show_tab_separator);

        // Calculate inner rect for the text window
        let inner_rect = match self.tab_bar_position {
            TabBarPosition::Top => Rect {
                x: window_rect.x + border_offset,
                y: window_rect.y + border_offset + tab_bar_height + separator_offset,
                width: window_rect.width.saturating_sub(2 * border_offset),
                height: window_rect
                    .height
                    .saturating_sub(2 * border_offset + tab_bar_height + separator_offset),
            },
            TabBarPosition::Bottom => Rect {
                x: window_rect.x + border_offset,
                y: window_rect.y + border_offset,
                width: window_rect.width.saturating_sub(2 * border_offset),
                height: window_rect
                    .height
                    .saturating_sub(2 * border_offset + tab_bar_height + separator_offset),
            },
        };

        active_tab
            .window
            .mouse_to_text_coords(mouse_col, mouse_row, inner_rect)
    }

    /// Extract text from a selection range (delegated to active tab)
    #[must_use]
    pub fn extract_selection_text(
        &self,
        start_line: usize,
        start_col: usize,
        end_line: usize,
        end_col: usize,
    ) -> String {
        if let Some(active_tab) = self.tabs.get(self.active_tab_index) {
            active_tab
                .window
                .extract_selection_text(start_line, start_col, end_line, end_col)
        } else {
            String::new()
        }
    }

    /// Get visible lines info from the active tab (for link detection)
    /// Returns (`start_line_index`, `visible_lines_with_segments`)
    #[must_use]
    pub fn get_visible_lines_info(
        &self,
        visible_height: usize,
    ) -> (usize, Vec<super::text_window::LineSegments>) {
        if let Some(active_tab) = self.tabs.get(self.active_tab_index) {
            active_tab.window.get_visible_lines_info(visible_height)
        } else {
            (0, Vec::new())
        }
    }

    /// Check if this window has a border
    #[must_use]
    pub fn has_border(&self) -> bool {
        self.show_border
    }

    /// Check if tab bar is at the top
    #[must_use]
    pub fn tab_bar_at_top(&self) -> bool {
        self.tab_bar_position == TabBarPosition::Top
    }

    /// Check if any tabs have unread messages
    #[must_use]
    pub fn has_unread_tabs(&self) -> bool {
        self.tabs.iter().any(|t| t.has_unread)
    }

    /// Total wrapped line count across all tabs (for memory tracking)
    #[must_use]
    pub fn total_wrapped_line_count(&self) -> usize {
        self.tabs
            .iter()
            .map(|t| t.window.wrapped_line_count())
            .sum()
    }

    /// The tabs put in `new_order`, by name; a tab it leaves out goes last.
    /// The tab shown stays shown.
    pub fn reorder_tabs(&mut self, new_order: &[String]) {
        let active_name = self.tabs.get(self.active_tab_index).map(|t| t.name.clone());
        let mut new_tabs = Vec::new();
        for name in new_order {
            if let Some(idx) = self.tabs.iter().position(|t| &t.name == name) {
                new_tabs.push(self.tabs.remove(idx));
            }
        }
        // Add any tabs that weren't in the new order
        new_tabs.append(&mut self.tabs);
        self.tabs = new_tabs;

        // Reset active index to previously active tab if it still exists
        if let Some(active_name) = active_name {
            if let Some(new_idx) = self.tabs.iter().position(|t| t.name == active_name) {
                self.active_tab_index = new_idx;
            } else {
                self.active_tab_index = 0;
            }
        } else {
            self.active_tab_index = 0;
        }
    }

    /// Mark a tab as having unread content, incrementing its counter by `count`
    pub fn mark_tab_unread(&mut self, index: usize, count: usize) {
        if let Some(tab) = self.tabs.get_mut(index)
            && count > 0
            && !tab.ignore_activity
        {
            tab.has_unread = true;
            tab.unread_count = tab.unread_count.saturating_add(count);
        }
    }

    /// A run of text added to the line being built in the tab named `tab_name`.
    pub fn add_text_to_tab(&mut self, tab_name: &str, styled: super::text_window::StyledText) {
        if let Some((idx, tab)) = self
            .tabs
            .iter_mut()
            .enumerate()
            .find(|(_, t)| t.name == tab_name)
        {
            tab.window.add_text(styled);

            // Mark as unread if not active tab
            if idx != self.active_tab_index && !tab.ignore_activity {
                tab.has_unread = true;
                tab.unread_count += 1;
            }
        }
    }

    /// The line being built in the tab named `tab_name` finished.
    pub fn finish_line_for_tab(&mut self, tab_name: &str, width: u16) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.name == tab_name) {
            tab.window.finish_line(width);
        }
    }

    /// The shown tab scrolled back by `amount` lines.
    pub fn scroll_up(&mut self, amount: usize) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.scroll_up(amount);
        }
    }

    /// The shown tab scrolled forward by `amount` lines.
    pub fn scroll_down(&mut self, amount: usize) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.scroll_down(amount);
        }
    }

    ///
    /// # Errors
    ///
    /// `pattern` is not a regular expression.
    pub fn start_search(&mut self, pattern: &str) -> Result<usize, regex::Error> {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.start_search(pattern)
        } else {
            Ok(0)
        }
    }

    /// The shown tab's search ended.
    pub fn clear_search(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.clear_search();
        }
    }

    /// The shown tab moved to its search's next match: whether there was one.
    pub fn next_match(&mut self) -> bool {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.next_match()
        } else {
            false
        }
    }

    /// The shown tab moved to its search's previous match: whether there was one.
    pub fn prev_match(&mut self) -> bool {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.prev_match()
        } else {
            false
        }
    }

    /// Check if the active tab is scrolled back (not at bottom)
    #[must_use]
    pub fn is_scrolled_back(&self) -> bool {
        self.tabs
            .get(self.active_tab_index)
            .is_some_and(|tab| tab.window.is_scrolled_back())
    }

    /// Check if the active tab is frozen for selection
    #[must_use]
    pub fn is_frozen_for_selection(&self) -> bool {
        self.tabs
            .get(self.active_tab_index)
            .is_some_and(|tab| tab.window.is_frozen_for_selection())
    }

    /// Freeze the active tab's buffer for selection (new lines go to pending queue)
    pub fn freeze_for_selection(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.freeze_for_selection();
        }
    }

    /// Unfreeze the active tab and apply any pending lines
    pub fn unfreeze_and_apply_pending(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.unfreeze_and_apply_pending();
        }
    }

    /// Which match of the shown tab's search is shown, and how many there are.
    #[must_use]
    pub fn search_info(&self) -> Option<(usize, usize)> {
        self.tabs
            .get(self.active_tab_index)
            .and_then(|tab| tab.window.search_info())
    }

    /// Whether its border is drawn, and its style and colour.
    pub fn set_border_config(&mut self, show: bool, style: Option<String>, color: Option<String>) {
        self.show_border = show;
        self.border_style = style;
        self.border_color = color;
    }

    /// Which of its border's edges are drawn.
    pub fn set_border_sides(&mut self, sides: crate::layout::vellum_schema::BorderSides) {
        self.border_sides = sides;
    }

    /// Whether what is behind it shows through.
    pub fn set_transparent_background(&mut self, transparent: bool) {
        self.transparent_background = transparent;
    }

    /// The colour behind it, `#rrggbb`.
    pub fn set_background_color(&mut self, color: Option<String>) {
        self.background_color = color;
    }

    /// Its text's colour and the colour behind it, for it and every tab.
    pub fn apply_window_colors(
        &mut self,
        text_color: Option<String>,
        background_color: Option<String>,
    ) {
        for tab in &mut self.tabs {
            tab.window.set_text_color(text_color.clone());
            tab.window.set_background_color(background_color.clone());
        }
        self.content_text_color = text_color;
        self.background_color = background_color;
    }

    /// The tab whose name is at column `x` of the tab bar.
    #[must_use]
    pub fn get_tab_at_position(&self, x: u16, tab_bar_rect: Rect) -> Option<usize> {
        let mut curr_x = tab_bar_rect.x;

        for (idx, tab) in self.tabs.iter().enumerate() {
            if curr_x >= tab_bar_rect.right() {
                break;
            }
            let tab_text = if idx == self.active_tab_index {
                tab.name.clone()
            } else if tab.has_unread {
                format!("{}{}", self.tab_unread_prefix, tab.name)
            } else {
                tab.name.clone()
            };

            let tab_width = u16::try_from(tab_text.chars().count()).unwrap_or(u16::MAX);
            let divider_width = if idx < self.tabs.len() - 1 { 3 } else { 0 }; // " | "

            if x >= curr_x && x < curr_x + tab_width + divider_width {
                return Some(idx);
            }

            curr_x += tab_width + divider_width;
        }

        None
    }

    /// Compute the tab bar and content areas for a given outer window rect
    #[must_use]
    pub fn tab_bar_rect(&self, outer: Rect) -> Rect {
        // Match render() logic for border handling
        let inner_area = if self.show_border {
            let mut block = Block::default();
            let border_type = crate::chrome::border_type(
                &self
                    .border_style
                    .as_deref()
                    .unwrap_or("single")
                    .to_lowercase(),
            );
            let borders = crate::vellum::support::to_ratatui_borders(&self.border_sides);
            block = block.borders(borders).border_type(border_type);
            block.inner(outer)
        } else {
            outer
        };

        match self.tab_bar_position {
            TabBarPosition::Top => Rect {
                x: inner_area.x,
                y: inner_area.y,
                width: inner_area.width,
                height: 1,
            },
            TabBarPosition::Bottom => Rect {
                x: inner_area.x,
                y: inner_area.y + inner_area.height.saturating_sub(1),
                width: inner_area.width,
                height: 1,
            },
        }
    }

    /// A colour as a setting writes it, `#rrggbb` or a colour's name; none
    /// for `-`, which means unset, or one that does not read.
    fn parse_color(written: &str) -> Option<Color> {
        crate::vellum::support::parse_color_to_ratatui(written)
    }

    /// The colour behind it: its own, else the theme's; none when what is
    /// behind shows through.
    fn background(&self, theme: &AppTheme) -> Option<Color> {
        if self.transparent_background {
            return None;
        }
        Some(
            self.background_color
                .as_deref()
                .and_then(Self::parse_color)
                .unwrap_or_else(|| {
                    crate::vellum::support::to_ratatui_color(theme.window_background)
                }),
        )
    }

    /// Its border's look: its own colour, or, while it has the keyboard,
    /// `focused_border` in bold; over its background.
    fn border_look(&self, drawn: Drawn<'_>, background: Option<Color>) -> Style {
        let mut style = Style::default();
        if let Some(color) = self.border_color.as_deref().and_then(Self::parse_color) {
            style = style.fg(color);
        }
        if drawn.focused {
            style = style
                .fg(crate::vellum::support::to_ratatui_color(
                    drawn.focused_border,
                ))
                .add_modifier(Modifier::BOLD);
        }
        if let Some(background) = background {
            style = style.bg(background);
        }
        style
    }

    /// Where the shown tab's lines are drawn in `area`, a window with no
    /// border of its own: below or above the tab bar and its line.
    #[must_use]
    pub fn lines_rect(&self, area: Rect) -> Rect {
        self.split(area).1
    }

    /// The inside split into the tab bar, the shown tab's lines, and the
    /// line between them when one is drawn.
    fn split(&self, inner: Rect) -> (Rect, Rect, Option<Rect>) {
        let row = |y: u16| Rect {
            x: inner.x,
            y,
            width: inner.width,
            height: 1,
        };
        let rest = inner.height.saturating_sub(1);
        let (bar, mut content) = match self.tab_bar_position {
            TabBarPosition::Top => (
                row(inner.y),
                Rect {
                    y: inner.y + 1,
                    height: rest,
                    ..inner
                },
            ),
            TabBarPosition::Bottom => (
                row(inner.y + rest),
                Rect {
                    height: rest,
                    ..inner
                },
            ),
        };
        if !self.show_tab_separator || content.height == 0 {
            return (bar, content, None);
        }
        let separator = match self.tab_bar_position {
            TabBarPosition::Top => {
                let line = Rect {
                    height: 1,
                    ..content
                };
                content.y = content.y.saturating_add(1);
                line
            }
            TabBarPosition::Bottom => Rect {
                y: content.y.saturating_add(content.height.saturating_sub(1)),
                height: 1,
                ..content
            },
        };
        content.height = content.height.saturating_sub(1);
        (bar, content, Some(separator))
    }

    /// The line between the tab bar and the lines, with how far the shown
    /// tab is scrolled back at its left when it is.
    fn draw_separator(&self, line: Rect, buf: &mut Buffer) {
        if line.width == 0 || line.y >= buf.area().height {
            return;
        }
        let color = self
            .border_color
            .as_deref()
            .and_then(Self::parse_color)
            .or_else(|| {
                self.tab_inactive_color
                    .as_deref()
                    .and_then(Self::parse_color)
            })
            .unwrap_or(Color::DarkGray);
        let style = Style::default().fg(color);
        let right = line.right().min(buf.area().width);
        for x in line.x..right {
            buf[(x, line.y)].set_char('-').set_style(style);
        }
        let scrolled = self
            .tabs
            .get(self.active_tab_index)
            .and_then(|tab| tab.window.get_scroll_indicator())
            .map(|n| format!("[{n}]"));
        for (x, ch) in (line.x..right).zip(scrolled.unwrap_or_default().chars()) {
            buf[(x, line.y)].set_char(ch).set_style(style);
        }
    }

    /// It drawn into `area` as `drawn` says, its border and tabs as `theme`
    /// says.
    pub fn render_with_focus(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        drawn: Drawn<'_>,
        theme: &AppTheme,
    ) {
        if self.tabs.is_empty() {
            return;
        }
        let border_type =
            crate::chrome::border_type(self.border_style.as_deref().unwrap_or("single"));
        let background = self.background(theme);
        let inner_area = crate::chrome::block_with_title(
            buf,
            area,
            (self.show_border, &self.border_sides),
            (border_type, self.border_look(drawn, background)),
            (&self.title, self.title_position),
        );
        let (tab_bar_area, content_area, separator) = self.split(inner_area);
        if let Some(background) = background {
            for part in [Some(tab_bar_area), Some(content_area), separator]
                .into_iter()
                .flatten()
            {
                crate::vellum::support::paint(part, buf, background);
            }
        }
        self.render_tab_bar(tab_bar_area, buf);
        if let Some(separator) = separator {
            self.draw_separator(separator, buf);
        }
        if let Some(tab) = self.tabs.get_mut(self.active_tab_index) {
            tab.window.render_with_focus(content_area, buf, drawn);
        }
    }

    /// It drawn into `area` with nothing selected and no keyboard.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer) {
        let theme = crate::vellum::support::AppTheme::default();
        let drawn = Drawn {
            focused: false,
            selection: None,
            selection_bg: "#4a4a4a",
            window: 0,
            focused_border: theme.window_border_focused,
        };
        self.render_with_focus(area, buf, drawn, &theme);
    }

    fn render_tab_bar(&self, area: Rect, buf: &mut Buffer) {
        let active_color = self
            .tab_active_color
            .as_deref()
            .and_then(Self::parse_color)
            .unwrap_or(Color::Yellow);
        let inactive_color = self
            .tab_inactive_color
            .as_deref()
            .and_then(Self::parse_color)
            .unwrap_or(Color::DarkGray);
        let unread_color = self
            .tab_unread_color
            .as_deref()
            .and_then(Self::parse_color)
            .unwrap_or(Color::White);

        let mut x = area.x;
        let divider = " | ";

        for (idx, tab) in self.tabs.iter().enumerate() {
            if x >= area.right() {
                break;
            }

            // Determine tab text and style
            let ignore_activity = tab.ignore_activity;
            let (raw_text, style) = if idx == self.active_tab_index {
                (
                    tab.name.clone(),
                    Style::default()
                        .fg(active_color)
                        .add_modifier(Modifier::BOLD),
                )
            } else if tab.has_unread && !ignore_activity {
                (
                    format!("{}{}", self.tab_unread_prefix, tab.name),
                    Style::default().fg(unread_color),
                )
            } else {
                (tab.name.clone(), Style::default().fg(inactive_color))
            };

            // Compute available width for this tab (leave space for divider if needed)
            let remaining = area.right().saturating_sub(x);
            if remaining == 0 {
                break;
            }
            let max_label_width = if idx < self.tabs.len() - 1
                && remaining > u16::try_from(divider.len()).unwrap_or(u16::MAX)
            {
                remaining.saturating_sub(u16::try_from(divider.len()).unwrap_or(u16::MAX))
            } else {
                remaining
            };

            // Truncate with ellipsis if needed
            let tab_text =
                if u16::try_from(raw_text.chars().count()).unwrap_or(u16::MAX) > max_label_width {
                    if max_label_width == 0 {
                        String::new()
                    } else if max_label_width == 1 {
                        "…".to_string()
                    } else if max_label_width == 2 {
                        "…".repeat(2)
                    } else {
                        let take_len = max_label_width.saturating_sub(1) as usize;
                        let mut truncated = String::new();
                        for ch in raw_text.chars().take(take_len) {
                            truncated.push(ch);
                        }
                        truncated.push('…');
                        truncated
                    }
                } else {
                    raw_text
                };

            // Render tab text
            for ch in tab_text.chars() {
                if x >= area.right() {
                    break;
                }
                buf[(x, area.y)].set_char(ch).set_style(style);
                x += 1;
            }

            // Render divider if not last tab
            if idx < self.tabs.len() - 1 && x < area.right() {
                for ch in divider.chars() {
                    if x >= area.right() {
                        break;
                    }
                    buf[(x, area.y)]
                        .set_char(ch)
                        .set_style(Style::default().fg(inactive_color));
                    x += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_window() -> TabbedTextWindow {
        let mut window = TabbedTextWindow::new("Tabs", TabBarPosition::Top);
        window.add_tab("Main".to_string(), 100, false, false);
        window.add_tab("Thoughts".to_string(), 100, false, false);
        window
    }

    #[test]
    fn test_add_tab_and_get_names() {
        let window = make_window();
        let names = window.get_tab_names();
        assert_eq!(names, vec!["Main".to_string(), "Thoughts".to_string()]);
    }

    #[test]
    fn test_handle_mouse_click_switches_tab() {
        let mut window = make_window();
        let rect = Rect::new(0, 0, 20, 5);

        // Tab bar is inside border, first tab starts at x=1, y=1 with divider " | "
        let clicked = window.handle_mouse_click(rect, 8, 1);
        assert!(clicked);
        assert_eq!(window.get_active_tab_index(), 1);
    }

    #[test]
    fn test_remove_tab_disallows_last() {
        let mut window = TabbedTextWindow::new("Tabs", TabBarPosition::Top);
        window.add_tab("Main".to_string(), 100, false, false);
        assert!(!window.remove_tab("Main"));

        window.add_tab("Other".to_string(), 100, false, false);
        assert!(window.remove_tab("Main"));
        assert_eq!(window.get_tab_names(), vec!["Other".to_string()]);
        assert_eq!(window.get_active_tab_index(), 0);
    }

    #[test]
    fn test_reorder_tabs_preserves_active_by_name() {
        let mut window = make_window();
        window.add_tab("Other".to_string(), 100, false, false);
        window.switch_to_tab(2); // "Other"

        window.reorder_tabs(&["Other".to_string(), "Main".to_string()]);
        let names = window.get_tab_names();
        let active = window.get_active_tab_index();
        assert_eq!(names[active], "Other");
        assert_eq!(
            names,
            vec![
                "Other".to_string(),
                "Main".to_string(),
                "Thoughts".to_string()
            ]
        );
    }
}
