//! Quickbar widget for rendering quickbar entries in a single row.

use crate::vellum::support::QuickbarEntry;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Clear, Widget as RatatuiWidget},
};

/// What a click or Enter on the bar does.
#[derive(Clone, Debug)]
pub enum QuickbarAction {
    /// Opens the list of bars, to pick another.
    OpenSwitcher,
    /// Types a command.
    ExecuteCommand(String),
    /// Opens an object's menu.
    MenuRequest {
        /// The object's id.
        exist: String,
        /// Its noun.
        noun: String,
    },
}

#[derive(Clone, Debug)]
struct RenderedItem {
    start: u16,
    end: u16,
    selectable_index: Option<usize>,
    entry_index: Option<usize>,
    is_switcher: bool,
}

/// The game's quick bar: its links and labels in a row, with the mark that
/// opens the list of bars first.
pub struct Quickbar {
    entries: Vec<QuickbarEntry>,
    selected_index: usize,
    selectable_count: usize,
    visible_selectable_count: usize,
    rendered_items: Vec<RenderedItem>,

    title: String,
    show_border: bool,
    border_style: Option<String>,
    border_color: Option<Color>,
    border_sides: crate::layout::vellum_schema::BorderSides,
    background_color: Option<Color>,
    transparent_background: bool,
    text_color: Option<Color>,
    selection_fg: Option<Color>,
    selection_bg: Option<Color>,
}

impl Quickbar {
    /// A bar titled `title`, with nothing on it yet.
    #[must_use]
    pub fn new(title: &str) -> Self {
        Self {
            entries: Vec::new(),
            selected_index: 0,
            selectable_count: 1,
            visible_selectable_count: 1,
            rendered_items: Vec::new(),
            title: title.to_string(),
            show_border: true,
            border_style: None,
            border_color: None,
            border_sides: crate::layout::vellum_schema::BorderSides::default(),
            background_color: None,
            transparent_background: false,
            text_color: None,
            selection_fg: None,
            selection_bg: None,
        }
    }

    /// What is on the bar, in order.
    pub fn set_entries(&mut self, entries: Vec<QuickbarEntry>) {
        self.entries = entries;
        self.selectable_count = 1 + self
            .entries
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    QuickbarEntry::Link { .. } | QuickbarEntry::MenuLink { .. }
                )
            })
            .count();
        self.visible_selectable_count = self.selectable_count;
        if self.selected_index >= self.selectable_count {
            self.selected_index = self.selectable_count.saturating_sub(1);
        }
    }

    /// The entry picked moved by `delta`, round from one end to the other.
    pub fn move_selection(&mut self, delta: i32) {
        let count = self.visible_selectable_count.max(1);
        let next = i64::try_from(self.selected_index).unwrap_or(i64::MAX) + i64::from(delta);
        self.selected_index = if next < 0 {
            count - 1
        } else {
            usize::try_from(next)
                .ok()
                .filter(|next| *next < count)
                .unwrap_or(0)
        };
    }

    /// What the entry picked does.
    #[must_use]
    pub fn activate_selected(&self) -> Option<QuickbarAction> {
        if self.selected_index == 0 {
            return Some(QuickbarAction::OpenSwitcher);
        }

        let mut selectable_index = 0;
        for entry in &self.entries {
            if !matches!(
                entry,
                QuickbarEntry::Link { .. } | QuickbarEntry::MenuLink { .. }
            ) {
                continue;
            }
            selectable_index += 1;
            if selectable_index == self.selected_index {
                return Some(Self::entry_action(entry));
            }
        }

        None
    }

    /// What a click at `x`, `y` does.
    pub fn handle_click(&mut self, x: u16, y: u16, area: Rect) -> Option<QuickbarAction> {
        let inner = self.inner_rect(area);
        if inner.width == 0 || inner.height == 0 {
            return None;
        }
        if y != inner.y {
            return None;
        }
        if x < inner.x || x >= inner.x + inner.width {
            return None;
        }

        let local_x = x - inner.x;
        for item in &self.rendered_items {
            if local_x >= item.start && local_x < item.end {
                if let Some(selectable_index) = item.selectable_index {
                    self.selected_index = selectable_index;
                }
                if item.is_switcher {
                    return Some(QuickbarAction::OpenSwitcher);
                }
                if let Some(entry_index) = item.entry_index
                    && let Some(entry) = self.entries.get(entry_index)
                    && matches!(
                        entry,
                        QuickbarEntry::Link { .. } | QuickbarEntry::MenuLink { .. }
                    )
                {
                    return Some(Self::entry_action(entry));
                }
                return None;
            }
        }
        None
    }

    /// The bar's title.
    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    /// Whether its border is drawn, and its style and colour.
    pub fn set_border_config(&mut self, show: bool, style: Option<String>, color: Option<String>) {
        self.show_border = show;
        self.border_style = style;
        self.border_color = color.and_then(|c| Self::parse_color(&c));
    }

    /// Which of its border's edges are drawn.
    pub fn set_border_sides(&mut self, sides: crate::layout::vellum_schema::BorderSides) {
        self.border_sides = sides;
    }

    /// The colour behind it, `#rrggbb`.
    pub fn set_background_color(&mut self, color: Option<String>) {
        self.background_color = color.and_then(|c| {
            let trimmed = c.trim().to_string();
            if trimmed.is_empty() || trimmed == "-" {
                None
            } else {
                Self::parse_color(&trimmed)
            }
        });
    }

    /// Its text's colour, `#rrggbb`.
    pub fn set_text_color(&mut self, color: Option<String>) {
        self.text_color = color.and_then(|c| Self::parse_color(&c));
    }

    /// The picked entry's colour and the colour behind it, `#rrggbb`.
    pub fn set_selection_colors(&mut self, fg: Option<String>, bg: Option<String>) {
        self.selection_fg = fg.and_then(|c| Self::parse_color(&c));
        self.selection_bg = bg.and_then(|c| Self::parse_color(&c));
    }

    /// Whether what is behind it shows through.
    pub fn set_transparent_background(&mut self, transparent: bool) {
        self.transparent_background = transparent;
    }

    /// It drawn into `area`, the picked entry marked while it has the keyboard.
    pub fn render(&mut self, area: Rect, buf: &mut Buffer, focused: bool) {
        if area.width == 0 || area.height == 0 {
            return;
        }

        Clear.render(area, buf);

        if !self.transparent_background
            && let Some(bg_color) = self.background_color
        {
            crate::vellum::support::paint(area, buf, bg_color);
        }

        let mut block = Block::default();
        if self.show_border {
            let border_color = self.border_color.unwrap_or(Color::White);
            let mut borders = Borders::empty();
            if self.border_sides.top {
                borders |= Borders::TOP;
            }
            if self.border_sides.bottom {
                borders |= Borders::BOTTOM;
            }
            if self.border_sides.left {
                borders |= Borders::LEFT;
            }
            if self.border_sides.right {
                borders |= Borders::RIGHT;
            }
            block = block
                .borders(borders)
                .border_style(Style::default().fg(border_color));
            if let Some(ref style) = self.border_style {
                block = block.border_type(crate::chrome::border_type(style));
            }
            if !self.title.is_empty() {
                block = block.title(self.title.as_str());
            }
        }

        let inner = block.inner(area);
        block.render(area, buf);

        if inner.width == 0 || inner.height == 0 {
            return;
        }

        let (items, visible_selectable) = self.build_layout(inner.width);
        self.rendered_items = items;
        self.visible_selectable_count = visible_selectable.max(1);
        if self.selected_index >= self.visible_selectable_count {
            self.selected_index = self.visible_selectable_count.saturating_sub(1);
        }

        let row_y = inner.y;
        for item in &self.rendered_items {
            let is_selected = focused
                && item
                    .selectable_index
                    .is_some_and(|idx| idx == self.selected_index);
            let style = self.item_style(is_selected);
            let label = if item.is_switcher {
                ">>"
            } else if let Some(entry_index) = item.entry_index {
                Self::entry_label(&self.entries[entry_index])
            } else {
                Self::separator_label()
            };

            Self::render_text(
                buf,
                inner.x + item.start,
                row_y,
                label,
                style,
                inner.x + inner.width,
            );
        }
    }

    fn build_layout(&self, inner_width: u16) -> (Vec<RenderedItem>, usize) {
        let mut items = Vec::new();
        let mut cursor = 0u16;
        let mut selectable_index = 0usize;

        let switcher_len = 2u16;
        if cursor + switcher_len <= inner_width {
            items.push(RenderedItem {
                start: cursor,
                end: cursor + switcher_len,
                selectable_index: Some(selectable_index),
                entry_index: None,
                is_switcher: true,
            });
            cursor += switcher_len;
            selectable_index += 1;
        } else {
            return (items, selectable_index);
        }

        if cursor < inner_width {
            cursor += 1;
        }

        for (idx, entry) in self.entries.iter().enumerate() {
            let label = Self::entry_label(entry);
            let label_len = u16::try_from(label.chars().count()).unwrap_or(u16::MAX);
            if label_len == 0 {
                continue;
            }
            if cursor + label_len > inner_width {
                break;
            }

            let is_selectable = matches!(
                entry,
                QuickbarEntry::Link { .. } | QuickbarEntry::MenuLink { .. }
            );
            let item_selectable = if is_selectable {
                Some(selectable_index)
            } else {
                None
            };
            if is_selectable {
                selectable_index += 1;
            }

            items.push(RenderedItem {
                start: cursor,
                end: cursor + label_len,
                selectable_index: item_selectable,
                entry_index: Some(idx),
                is_switcher: false,
            });
            cursor += label_len;
        }

        (items, selectable_index)
    }

    fn entry_label(entry: &QuickbarEntry) -> &str {
        match entry {
            QuickbarEntry::Label { value, .. }
            | QuickbarEntry::Link { value, .. }
            | QuickbarEntry::MenuLink { value, .. } => value.as_str(),
            QuickbarEntry::Separator => Self::separator_label(),
        }
    }

    fn separator_label() -> &'static str {
        " | "
    }

    fn entry_action(entry: &QuickbarEntry) -> QuickbarAction {
        match entry {
            QuickbarEntry::Link { cmd, .. } => QuickbarAction::ExecuteCommand(format!("{cmd}\n")),
            QuickbarEntry::MenuLink { exist, noun, .. } => QuickbarAction::MenuRequest {
                exist: exist.clone(),
                noun: noun.clone(),
            },
            QuickbarEntry::Label { .. } | QuickbarEntry::Separator => QuickbarAction::OpenSwitcher,
        }
    }

    fn item_style(&self, selected: bool) -> Style {
        let mut style = Style::default();
        if let Some(fg) = self.text_color {
            style = style.fg(fg);
        }
        if let Some(bg) = self.background_color
            && !self.transparent_background
        {
            style = style.bg(bg);
        }
        if selected {
            if let Some(fg) = self.selection_fg {
                style = style.fg(fg);
            }
            if let Some(bg) = self.selection_bg {
                style = style.bg(bg);
            }
            style = style.add_modifier(Modifier::BOLD);
        }
        style
    }

    fn render_text(buf: &mut Buffer, x: u16, y: u16, text: &str, style: Style, max_x: u16) {
        for (cursor, ch) in (x..max_x).zip(text.chars()) {
            if cursor < buf.area().width && y < buf.area().height {
                buf[(cursor, y)]
                    .set_symbol(ch.encode_utf8(&mut [0; 4]))
                    .set_style(style);
            }
        }
    }

    fn inner_rect(&self, area: Rect) -> Rect {
        self.build_block().inner(area)
    }

    fn parse_color(hex: &str) -> Option<Color> {
        crate::vellum::support::parse_color_to_ratatui(hex)
    }

    fn build_block(&self) -> Block<'_> {
        let mut block = Block::default();
        if self.show_border {
            let mut borders = Borders::empty();
            if self.border_sides.top {
                borders |= Borders::TOP;
            }
            if self.border_sides.bottom {
                borders |= Borders::BOTTOM;
            }
            if self.border_sides.left {
                borders |= Borders::LEFT;
            }
            if self.border_sides.right {
                borders |= Borders::RIGHT;
            }
            block = block.borders(borders);
            if let Some(ref style) = self.border_style {
                block = block.border_type(crate::chrome::border_type(style));
            }
        }
        if !self.title.is_empty() && self.show_border {
            block = block.title(self.title.as_str());
        }
        block
    }
}
