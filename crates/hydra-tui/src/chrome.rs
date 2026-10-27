//! A window's chrome as its layout sets it: its border on the sides it has,
//! in its style and colour, over its background, and its title where it
//! sits on the top or bottom edge, the border drawn behind it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::symbols;
use ratatui::widgets::{Block, BorderType, Borders, Widget};

use crate::layout::vellum_schema::{BorderSides, WindowBase};
use crate::theme::Colors;

/// Where a window's title sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlePosition {
    /// The top edge, at the left.
    TopLeft,
    /// The top edge, in the middle.
    TopCenter,
    /// The top edge, at the right.
    TopRight,
    /// The bottom edge, at the left.
    BottomLeft,
    /// The bottom edge, in the middle.
    BottomCenter,
    /// The bottom edge, at the right.
    BottomRight,
}

impl TitlePosition {
    /// As the layout file writes it; the top left for a word it does not
    /// know.
    #[must_use]
    pub fn of(value: &str) -> Self {
        match value.to_lowercase().as_str() {
            "top-center" => Self::TopCenter,
            "top-right" => Self::TopRight,
            "bottom-left" => Self::BottomLeft,
            "bottom-center" => Self::BottomCenter,
            "bottom-right" => Self::BottomRight,
            _ => Self::TopLeft,
        }
    }

    /// How far into `width` a title `title_len` long starts.
    #[must_use]
    pub const fn offset(width: u16, title_len: u16, position: Self) -> u16 {
        match position {
            Self::TopLeft | Self::BottomLeft => 0,
            Self::TopCenter | Self::BottomCenter => width.saturating_sub(title_len) / 2,
            Self::TopRight | Self::BottomRight => width.saturating_sub(title_len),
        }
    }

    /// Whether it is on the top edge.
    #[must_use]
    pub const fn on_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopCenter | Self::TopRight)
    }
}

/// The sides a window's border is on, as ratatui draws them: all four when
/// the file turned every side off.
#[must_use]
pub fn borders(sides: &BorderSides) -> Borders {
    let mut borders = Borders::empty();
    if sides.top {
        borders |= Borders::TOP;
    }
    if sides.bottom {
        borders |= Borders::BOTTOM;
    }
    if sides.left {
        borders |= Borders::LEFT;
    }
    if sides.right {
        borders |= Borders::RIGHT;
    }
    if borders.is_empty() {
        Borders::ALL
    } else {
        borders
    }
}

/// The border style the file names.
#[must_use]
pub fn border_type(style: &str) -> BorderType {
    match style {
        "double" => BorderType::Double,
        "rounded" => BorderType::Rounded,
        "thick" => BorderType::Thick,
        "quadrant_inside" => BorderType::QuadrantInside,
        "quadrant_outside" => BorderType::QuadrantOutside,
        _ => BorderType::Plain,
    }
}

/// A colour a window's settings give, `#rrggbb`; none for none or a word
/// that is not one.
#[must_use]
pub fn color_of(written: Option<&str>) -> Option<Color> {
    written
        .and_then(hydra_ui::theme::parse_hex)
        .map(crate::theme::rgb)
}

/// Draw the chrome of a window `base` sets over `area`: its background,
/// unless it is transparent, then its border on the sides it has, in its
/// colour or `border_style`'s, and `title` where it sits. The inside left
/// for its widget.
pub fn frame(
    buf: &mut Buffer,
    area: Rect,
    base: &WindowBase,
    (title, border_style): (&str, Style),
    colors: &Colors,
) -> Rect {
    if !base.transparent_background {
        let ground = color_of(base.background_color.as_deref())
            .unwrap_or_else(|| colors.color(hydra_ui::theme::Token::Canvas));
        buf.set_style(area, Style::new().bg(ground));
    }
    let border_style = match color_of(base.border_color.as_deref()) {
        Some(color) => border_style.fg(color),
        None => border_style,
    };
    block_with_title(
        buf,
        area,
        (base.show_border, &base.border_sides),
        (border_type(&base.border_style), border_style),
        (title, TitlePosition::of(&base.title_position)),
    )
}

/// A border block over `area` with `title` laid over its edge where it
/// sits, the border drawn behind it. The inside, as the block leaves it.
pub fn block_with_title(
    buf: &mut Buffer,
    area: Rect,
    (show_border, sides): (bool, &BorderSides),
    (border_type, border_style): (BorderType, Style),
    (title, position): (&str, TitlePosition),
) -> Rect {
    let block = Block::default()
        .borders(borders(sides))
        .border_type(border_type)
        .border_style(border_style);
    let inner = if show_border { block.inner(area) } else { area };
    if show_border {
        block.render(area, buf);
    }
    // No title with no border to sit on, nor an empty one.
    if !show_border || title.is_empty() || area.width == 0 || area.height == 0 {
        return inner;
    }
    let left_pad = u16::from(sides.left);
    let right_pad = u16::from(sides.right);
    let available = area.width.saturating_sub(left_pad + right_pad);
    if available == 0 {
        return inner;
    }
    let title_len = u16::try_from(title.chars().count()).unwrap_or(u16::MAX);
    let trimmed = title_len.min(available);
    let offset = TitlePosition::offset(available, trimmed, position);
    let start_x = area.x + left_pad + offset.min(available.saturating_sub(trimmed));
    let set = |top: bool| {
        if top {
            match border_type {
                BorderType::Rounded => symbols::border::ROUNDED,
                BorderType::Double => symbols::border::DOUBLE,
                BorderType::Thick => symbols::border::THICK,
                BorderType::QuadrantInside | BorderType::QuadrantOutside => {
                    symbols::border::QUADRANT_INSIDE
                }
                BorderType::Plain => symbols::border::PLAIN,
            }
            .horizontal_top
        } else {
            match border_type {
                BorderType::Rounded => symbols::border::ROUNDED,
                BorderType::Double => symbols::border::DOUBLE,
                BorderType::Thick => symbols::border::THICK,
                BorderType::QuadrantInside | BorderType::QuadrantOutside => {
                    symbols::border::QUADRANT_INSIDE
                }
                BorderType::Plain => symbols::border::PLAIN,
            }
            .horizontal_bottom
        }
    };
    let (title_y, line) = if position.on_top() {
        (area.y, sides.top.then(|| set(true)))
    } else {
        (
            area.y + area.height.saturating_sub(1),
            sides.bottom.then(|| set(false)),
        )
    };
    let border_color = border_style.fg.unwrap_or(Color::White);
    // The edge drawn afresh under the title, so a shorter one leaves none
    // of the longer behind.
    let start_line = area.x + left_pad;
    let end_line = area.x + area.width.saturating_sub(right_pad + 1);
    if end_line >= start_line {
        let clear = line.and_then(|line| line.chars().next()).unwrap_or(' ');
        for x in start_line..=end_line {
            buf[(x, title_y)]
                .set_char(clear)
                .set_style(Style::default().fg(border_color));
        }
    }
    for (at, c) in title.chars().take(usize::from(trimmed)).enumerate() {
        let x = start_x + u16::try_from(at).unwrap_or(u16::MAX);
        if x < area.x + area.width {
            buf[(x, title_y)].set_char(c).set_style(
                Style::default()
                    .fg(border_color)
                    .add_modifier(border_style.add_modifier),
            );
        }
    }
    inner
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(buf: &Buffer, y: u16) -> String {
        (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol().to_owned())
            .collect()
    }

    /// The title sits where the window says, on the top or the bottom
    /// edge, the border behind it.
    #[test]
    fn the_title_sits_where_it_is_set() {
        let area = Rect::new(0, 0, 12, 3);
        let mut buf = Buffer::empty(area);
        let inner = block_with_title(
            &mut buf,
            area,
            (true, &BorderSides::default()),
            (BorderType::Plain, Style::default()),
            ("Room", TitlePosition::TopRight),
        );
        assert_eq!(row(&buf, 0), "┌──────Room┐");
        assert_eq!(inner, Rect::new(1, 1, 10, 1));
        let mut buf = Buffer::empty(area);
        block_with_title(
            &mut buf,
            area,
            (true, &BorderSides::default()),
            (BorderType::Plain, Style::default()),
            ("Room", TitlePosition::BottomCenter),
        );
        assert_eq!(row(&buf, 2), "└───Room───┘");
    }

    /// A window with its left and right sides alone has its inside from
    /// top to bottom.
    #[test]
    fn the_sides_a_window_has_are_drawn() {
        let sides = BorderSides {
            top: false,
            bottom: false,
            left: true,
            right: true,
        };
        let area = Rect::new(0, 0, 6, 1);
        let mut buf = Buffer::empty(area);
        let inner = block_with_title(
            &mut buf,
            area,
            (true, &sides),
            (BorderType::Plain, Style::default()),
            ("", TitlePosition::TopLeft),
        );
        assert_eq!(row(&buf, 0), "│    │");
        assert_eq!(inner, Rect::new(1, 0, 4, 1));
    }
}
