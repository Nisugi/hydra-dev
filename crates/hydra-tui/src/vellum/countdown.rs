//! A countdown: the roundtime, the cast time. The seconds left, then a
//! block for each second, so how long is seen at a glance.

use crate::chrome::TitlePosition;
use crate::vellum::support;
use crate::vellum::support::parse_color_to_ratatui;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
};
use std::time::{SystemTime, UNIX_EPOCH};

/// A countdown widget for displaying roundtime, casttime, stuntime, etc.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one of the window's own switches"
)]
pub struct Countdown {
    label: String,
    end_time: i64, // Unix timestamp when countdown ends
    show_border: bool,
    border_style: Option<String>,
    border_color: Option<String>,
    border_sides: crate::layout::vellum_schema::BorderSides,
    title_position: TitlePosition,
    text_color: Option<String>,
    background_color: Option<String>,
    transparent_background: bool,
    icon: char,            // Character to use for countdown blocks
    show_when_zero: bool,  // Keep "label 0" visible at rest instead of hiding
    count_past_zero: bool, // Run negative after expiry (window timers like pulse)
}

impl Countdown {
    /// A countdown titled `label`, at nothing.
    #[must_use]
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_string(),
            end_time: 0,
            show_border: true,
            border_style: None,
            border_color: None,
            border_sides: crate::layout::vellum_schema::BorderSides::default(),
            title_position: TitlePosition::TopLeft,
            text_color: None,
            background_color: None,
            transparent_background: false,
            icon: '█', // Default to filled block
            show_when_zero: false,
            count_past_zero: false,
        }
    }

    /// The character its bar is drawn with.
    pub fn set_icon(&mut self, icon: char) {
        self.icon = icon;
    }

    /// When true, the timer stays visible at rest showing "label  0" (no
    /// blocks) instead of hiding when it reaches zero.
    pub fn set_show_when_zero(&mut self, show: bool) {
        self.show_when_zero = show;
    }

    /// When true, an expired timer keeps counting (-1, -2, ...) instead of
    /// clamping at 0 - for timers whose expiry is a window, not a moment
    /// (the pulse clock reads 0 at the earliest arrival and runs negative
    /// through the min..max window).
    pub fn set_count_past_zero(&mut self, count: bool) {
        self.count_past_zero = count;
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
        self.border_color = border_color;
    }

    /// Which of its border's edges are drawn.
    pub fn set_border_sides(&mut self, sides: crate::layout::vellum_schema::BorderSides) {
        self.border_sides = sides;
    }

    /// Where its title sits on the border.
    pub fn set_title_position(&mut self, position: &str) {
        self.title_position = TitlePosition::of(position);
    }

    /// Its title.
    pub fn set_title(&mut self, title: String) {
        self.label = title;
    }

    /// Its text's colour, `#rrggbb`.
    pub fn set_text_color(&mut self, color: Option<String>) {
        self.text_color = color;
    }

    /// The colour behind it, `#rrggbb`.
    pub fn set_background_color(&mut self, color: Option<String>) {
        self.background_color = color;
    }

    /// Whether what is behind it shows through.
    pub fn set_transparent_background(&mut self, transparent: bool) {
        self.transparent_background = transparent;
    }

    /// When it ends, in the server's seconds.
    pub fn set_end_time(&mut self, end_time: i64) {
        self.end_time = end_time;
    }

    /// Get remaining whole seconds, ceiling-rounded ("time until free").
    ///
    /// Applies `server_time_offset` to local time to account for clock drift.
    /// "Now" is taken to the millisecond, so no second is lost to rounding on
    /// top of the server's whole-second end time. Rounding up means a "1"
    /// stays until the roundtime is over, then clears within a frame.
    fn remaining_seconds(&self, server_time_offset: i64) -> i64 {
        let now_ms = i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
        )
        .unwrap_or(i64::MAX);
        Self::remaining_seconds_from(self.end_time, server_time_offset, now_ms)
    }

    /// Pure ceiling math, split out so the boundary behavior is testable
    /// without depending on the wall clock. `end_time` and
    /// `server_time_offset` are whole-second server-domain values;
    /// `now_ms` carries millisecond precision.
    fn remaining_seconds_from(end_time: i64, server_time_offset: i64, now_ms: i64) -> i64 {
        // Lift the whole-second values into the millisecond domain so we
        // don't add floor bias on top of the server's 1s granularity.
        let remaining_ms = end_time * 1000 - (now_ms + server_time_offset * 1000);
        if remaining_ms <= 0 {
            0
        } else {
            (remaining_ms + 999) / 1000 // integer ceiling
        }
    }

    /// Signed variant for count-past-zero timers: positive future values
    /// ceiling like [`Self::remaining_seconds_from`]; overdue values floor
    /// (0 for the first second past expiry, then -1, -2, ...).
    fn remaining_seconds_signed_from(end_time: i64, server_time_offset: i64, now_ms: i64) -> i64 {
        let remaining_ms = end_time * 1000 - (now_ms + server_time_offset * 1000);
        if remaining_ms >= 0 {
            (remaining_ms + 999) / 1000
        } else {
            // Whole seconds overdue: 1..999ms -> 0, 1000..1999ms -> -1, ...
            -((-remaining_ms) / 1000)
        }
    }

    /// Parse a color string to ratatui Color (supports hex and color names)
    fn parse_color_opt(input: &str) -> Option<Color> {
        parse_color_to_ratatui(input)
    }

    /// The colour behind it, none when what is behind shows through, and its
    /// border's colour: its own settings', else the theme's.
    fn colors(&self, theme: &crate::vellum::support::AppTheme) -> (Option<Color>, Color) {
        let background = support::to_ratatui_color(theme.window_background);
        let bg_color = (!self.transparent_background).then(|| {
            self.background_color
                .as_deref()
                .and_then(Self::parse_color_opt)
                .unwrap_or(background)
        });
        let border_color = self
            .border_color
            .as_deref()
            .and_then(Self::parse_color_opt)
            .unwrap_or_else(|| support::to_ratatui_color(theme.window_border));
        (bg_color, border_color)
    }

    /// The seconds left, below zero once past the end when it counts past
    /// zero; and the same never below zero.
    fn seconds_left(&self, server_time_offset: i64) -> (i64, u32) {
        let now_ms = i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
        )
        .unwrap_or(i64::MAX);
        let signed = if self.count_past_zero && self.end_time > 0 {
            Self::remaining_seconds_signed_from(self.end_time, server_time_offset, now_ms)
        } else {
            self.remaining_seconds(server_time_offset).max(0)
        };
        (signed, u32::try_from(signed.max(0)).unwrap_or(u32::MAX))
    }

    /// It drawn into `area`.
    pub fn render(
        &self,
        area: Rect,
        buf: &mut Buffer,
        server_time_offset: i64,
        theme: &crate::vellum::support::AppTheme,
    ) {
        if area.width < 3 || area.height < 1 {
            return;
        }

        let (bg_color, border_color) = self.colors(theme);

        // Fill the full area with background to avoid bleed-through when transparent is false
        if let Some(bg) = bg_color {
            crate::vellum::support::paint(area, buf, bg);
        }

        // Build border parameters
        let border_type = crate::chrome::border_type(self.border_style.as_deref().unwrap_or(""));
        let border_style = Style::default()
            .fg(border_color)
            .bg(bg_color.unwrap_or(Color::Reset));

        // Render border/title respecting sides; obtain inner area
        let inner_area = crate::chrome::block_with_title(
            buf,
            area,
            (self.show_border, &self.border_sides),
            (border_type, border_style),
            (&self.label, self.title_position),
        );

        // No inside: the border alone, nothing over it.
        if inner_area.width == 0 || inner_area.height == 0 {
            return;
        }

        let (signed, remaining) = self.seconds_left(server_time_offset);

        let text_color = self
            .text_color
            .as_ref()
            .and_then(|c| Self::parse_color_opt(c))
            .unwrap_or(Color::White);

        // Clear the bar area with appropriate background
        let y = inner_area.y;
        if y < buf.area().height {
            for i in 0..inner_area.width {
                let x = inner_area.x + i;
                if x < buf.area().width {
                    buf[(x, y)].set_char(' ');
                    if let Some(bg) = bg_color {
                        buf[(x, y)].set_bg(bg);
                    }
                }
            }
        }

        // If countdown is 0, leave it blank (invisible) unless configured to
        // stay visible — then fall through to render " 0" with no blocks
        // (blocks_to_show computes to 0 for remaining == 0).
        // Count-past-zero timers with a real end time never blank: the
        // negative depth IS the information.
        if remaining == 0 && !self.show_when_zero && !(self.count_past_zero && signed < 0) {
            return;
        }

        // Right-align the number so it doesn't shift when going from 10->9
        // Reserve 2 chars for the number + 1 for space = 3 total
        // Format: " 9 ████████" or "10 ████████" (or "-4 " when overdue)
        let remaining_text = if signed < 0 {
            format!("{:>2} ", signed.max(-99))
        } else {
            format!("{remaining:>2} ")
        };
        let text_width = u16::try_from(remaining_text.len()).unwrap_or(u16::MAX); // Always 3 chars

        // Dynamic block-based countdown - adapts to widget width
        // Calculate max blocks based on available space after the number
        let max_blocks = if inner_area.width > text_width {
            u32::from(inner_area.width - text_width)
        } else {
            0
        };
        let blocks_to_show = remaining.min(max_blocks);

        // Render countdown number on the left (right-aligned within 3 chars)
        let y = inner_area.y;
        if y < buf.area().height {
            for (i, c) in remaining_text.chars().enumerate() {
                let x = inner_area.x + u16::try_from(i).unwrap_or(u16::MAX);
                if x < inner_area.x + inner_area.width && x < buf.area().width {
                    buf[(x, y)].set_char(c);
                    buf[(x, y)].set_fg(text_color);
                    if let Some(bg) = bg_color {
                        buf[(x, y)].set_bg(bg);
                    }
                }
            }

            // Render blocks after the number
            for i in 0..blocks_to_show {
                let pos = text_width + u16::try_from(i).unwrap_or(u16::MAX);
                if pos < inner_area.width {
                    let x = inner_area.x + pos;
                    if x < buf.area().width {
                        buf[(x, y)].set_char(self.icon);
                        buf[(x, y)].set_fg(text_color);
                        if let Some(bg) = bg_color {
                            buf[(x, y)].set_bg(bg);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn buffer_line(buf: &Buffer, y: u16, width: u16) -> String {
        let mut line = String::new();
        for x in 0..width {
            line.push_str(buf[(x, y)].symbol());
        }
        line
    }

    fn now_seconds() -> i64 {
        i64::try_from(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        )
        .unwrap()
    }

    #[test]
    fn test_remaining_seconds_ceilings_partial() {
        // Deterministic boundary check on the pure ceiling helper.
        // end = 110s, offset 0; sweep "now" across the final two seconds.
        let end = 110;
        // 1001ms remaining -> ceilings to 2.
        assert_eq!(Countdown::remaining_seconds_from(end, 0, 108_999), 2);
        // Exactly 1000ms remaining -> 1.
        assert_eq!(Countdown::remaining_seconds_from(end, 0, 109_000), 1);
        // 1ms remaining -> still 1.
        assert_eq!(Countdown::remaining_seconds_from(end, 0, 109_999), 1);
        // 0ms remaining -> 0.
        assert_eq!(Countdown::remaining_seconds_from(end, 0, 110_000), 0);
        // Past end -> clamped to 0, never negative.
        assert_eq!(Countdown::remaining_seconds_from(end, 0, 200_000), 0);
    }

    #[test]
    fn test_remaining_seconds_applies_server_offset() {
        // Server clock 5s ahead: end 110s, now 100_000ms, offset +5 -> 5s.
        assert_eq!(Countdown::remaining_seconds_from(110, 5, 100_000), 5);
    }

    #[test]
    fn test_render_blank_when_elapsed() {
        let mut countdown = Countdown::new("RT");
        countdown.set_border_config(false, None, None);
        countdown.set_end_time(now_seconds() - 1);

        let area = Rect::new(0, 0, 8, 1);
        let mut buf = Buffer::empty(area);
        let theme = crate::vellum::support::AppTheme::default();
        countdown.render(area, &mut buf, 0, &theme);

        let line = buffer_line(&buf, 0, area.width);
        assert!(line.trim().is_empty());
    }

    #[test]
    fn test_render_shows_blocks_when_active() {
        let mut countdown = Countdown::new("RT");
        countdown.set_border_config(false, None, None);
        countdown.set_icon('#');
        countdown.set_end_time(now_seconds() + 60);

        let area = Rect::new(0, 0, 10, 1);
        let mut buf = Buffer::empty(area);
        let theme = crate::vellum::support::AppTheme::default();
        countdown.render(area, &mut buf, 0, &theme);

        let line = buffer_line(&buf, 0, area.width);
        assert!(line.contains('#'));
    }

    #[test]
    fn test_render_zero_visible_when_show_when_zero() {
        let mut countdown = Countdown::new("RT");
        countdown.set_border_config(false, None, None);
        countdown.set_show_when_zero(true);
        countdown.set_end_time(now_seconds() - 1); // elapsed => remaining 0

        let area = Rect::new(0, 0, 8, 1);
        let mut buf = Buffer::empty(area);
        let theme = crate::vellum::support::AppTheme::default();
        countdown.render(area, &mut buf, 0, &theme);

        // Shows the right-aligned "0" (no blocks) instead of going blank.
        let line = buffer_line(&buf, 0, area.width);
        assert_eq!(line.trim(), "0", "got: {line:?}");
    }

    #[test]
    fn test_render_zero_hidden_by_default() {
        // Default (show_when_zero = false) still blanks at rest.
        let mut countdown = Countdown::new("RT");
        countdown.set_border_config(false, None, None);
        countdown.set_end_time(now_seconds() - 1);

        let area = Rect::new(0, 0, 8, 1);
        let mut buf = Buffer::empty(area);
        let theme = crate::vellum::support::AppTheme::default();
        countdown.render(area, &mut buf, 0, &theme);

        assert!(buffer_line(&buf, 0, area.width).trim().is_empty());
    }

    #[test]
    fn test_signed_math_counts_whole_seconds_overdue() {
        // end = 100s. 999ms overdue -> 0; 1000ms -> -1; 29s -> -29.
        assert_eq!(Countdown::remaining_seconds_signed_from(100, 0, 100_999), 0);
        assert_eq!(
            Countdown::remaining_seconds_signed_from(100, 0, 101_000),
            -1
        );
        assert_eq!(
            Countdown::remaining_seconds_signed_from(100, 0, 129_000),
            -29
        );
        // Future values still ceiling like the clamped helper.
        assert_eq!(Countdown::remaining_seconds_signed_from(100, 0, 98_999), 2);
    }

    #[test]
    fn test_render_negative_when_count_past_zero() {
        let mut countdown = Countdown::new("Pulse");
        countdown.set_border_config(false, None, None);
        countdown.set_count_past_zero(true);
        countdown.set_end_time(now_seconds() - 4); // ~4s overdue

        let area = Rect::new(0, 0, 8, 1);
        let mut buf = Buffer::empty(area);
        let theme = crate::vellum::support::AppTheme::default();
        countdown.render(area, &mut buf, 0, &theme);

        let line = buffer_line(&buf, 0, area.width);
        let shown = line.trim();
        assert!(
            shown == "-4" || shown == "-3" || shown == "-5",
            "negative overdue rendered, got {line:?}"
        );
    }

    #[test]
    fn test_background_color_fills_area() {
        let mut countdown = Countdown::new("RT");
        countdown.set_border_config(false, None, None);
        countdown.set_background_color(Some("#ff0000".to_string()));
        countdown.set_end_time(now_seconds() - 1);

        let area = Rect::new(0, 0, 4, 1);
        let mut buf = Buffer::empty(area);
        let theme = crate::vellum::support::AppTheme::default();
        countdown.render(area, &mut buf, 0, &theme);

        assert_eq!(buf[(0, 0)].bg, Color::Rgb(255, 0, 0));
    }
}
