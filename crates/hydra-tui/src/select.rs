//! Text chosen with the mouse in a window of text, and copied.
//!
//! A drag with the left button inside a window chooses the text from where
//! it was pressed to where the mouse is, as a reader's eye runs: the rest
//! of the first row, every row between, the last row up to the mouse. What
//! is chosen is drawn on the selection colour; when the button is let go it
//! is copied, each row a line, the spaces at their ends left off. A press
//! on a link is the link's, never a choice of text.
//!
//! The text is read back from each window's cells as they were last drawn,
//! which is what the player saw when choosing it.

use hydra_ui::theme::Token;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::theme::Colors;

/// Text being chosen in a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The window, by its place in the layout.
    pub window: usize,
    /// Its inside, where its text is drawn.
    pub area: Rect,
    /// The cell pressed.
    pub from: (u16, u16),
    /// The cell the mouse is over, kept inside the window.
    pub to: (u16, u16),
}

impl Selection {
    /// Text begun being chosen at `at` in window `window`, whose inside is
    /// `area`.
    #[must_use]
    pub fn new(window: usize, area: Rect, at: (u16, u16)) -> Self {
        let at = inside(area, at);
        Self {
            window,
            area,
            from: at,
            to: at,
        }
    }

    /// The mouse over `at`: the choice reaches it, or the window's edge
    /// nearest it.
    pub fn reach(&mut self, at: (u16, u16)) {
        self.to = inside(self.area, at);
    }

    /// Whether the mouse has left the cell pressed: more than a click.
    #[must_use]
    pub fn dragged(&self) -> bool {
        self.from != self.to
    }

    /// Its first and last cells, in reading order.
    fn ends(&self) -> ((u16, u16), (u16, u16)) {
        let key = |(x, y): (u16, u16)| (y, x);
        if key(self.from) <= key(self.to) {
            (self.from, self.to)
        } else {
            (self.to, self.from)
        }
    }

    /// The columns chosen on row `y`, first and last; none off it.
    fn columns(&self, y: u16) -> Option<(u16, u16)> {
        let ((first_x, first_y), (last_x, last_y)) = self.ends();
        if y < first_y || y > last_y || self.area.width == 0 {
            return None;
        }
        let start = if y == first_y { first_x } else { self.area.x };
        let end = if y == last_y {
            last_x
        } else {
            self.area.x + self.area.width - 1
        };
        Some((start, end))
    }

    /// Its cells drawn on the selection colour.
    pub fn paint(&self, buf: &mut Buffer, colors: &Colors) {
        let ground = colors.color(Token::Selection);
        for y in self.area.y..self.area.y + self.area.height {
            let Some((start, end)) = self.columns(y) else {
                continue;
            };
            for x in start..=end {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_bg(ground);
                }
            }
        }
    }
}

/// `at` kept inside `area`.
fn inside(area: Rect, (x, y): (u16, u16)) -> (u16, u16) {
    let right = (area.x + area.width).saturating_sub(1).max(area.x);
    let bottom = (area.y + area.height).saturating_sub(1).max(area.y);
    (x.clamp(area.x, right), y.clamp(area.y, bottom))
}

/// Each window's text as last drawn: its place, its inside, and each row
/// of its cells read back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown(Vec<(usize, Rect, Vec<String>)>);

impl Shown {
    /// Nothing kept: a frame is about to be drawn.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// Window `window`'s inside `area`, as drawn in `buf`, kept.
    pub fn keep(&mut self, window: usize, area: Rect, buf: &Buffer) {
        let area = area.intersection(buf.area);
        let rows = (area.y..area.y + area.height)
            .map(|y| row_text(buf, area, y))
            .collect();
        self.0.push((window, area, rows));
    }

    /// The window whose inside holds `at`, the last drawn on top, and its
    /// inside.
    #[must_use]
    pub fn window_at(&self, (x, y): (u16, u16)) -> Option<(usize, Rect)> {
        self.0
            .iter()
            .rev()
            .find(|(_, area, _)| {
                x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height
            })
            .map(|(window, area, _)| (*window, *area))
    }

    /// The text `selection` chose, as last drawn: each row a line, the
    /// spaces at their ends left off.
    #[must_use]
    pub fn text(&self, selection: &Selection) -> String {
        let Some((_, area, rows)) = self
            .0
            .iter()
            .rev()
            .find(|(window, _, _)| *window == selection.window)
        else {
            return String::new();
        };
        let mut lines = Vec::new();
        for (row, text) in rows.iter().enumerate() {
            let y = area.y + u16::try_from(row).unwrap_or(u16::MAX);
            let Some((start, end)) = selection.columns(y) else {
                continue;
            };
            lines.push(columns_of(text, area.x, (start, end)).trim_end().to_owned());
        }
        lines.join("\n")
    }
}

/// Row `y` of `area` in `buf`, as the cells read: a wide character once,
/// the cell it hides after it not.
fn row_text(buf: &Buffer, area: Rect, y: u16) -> String {
    let mut text = String::new();
    let mut x = area.x;
    while x < area.x + area.width {
        let symbol = buf[(x, y)].symbol();
        text.push_str(symbol);
        x += u16::try_from(symbol.width().max(1)).unwrap_or(1);
    }
    text
}

/// What `text`, a row drawn from column `left`, holds from column `start`
/// to column `end`: each character whose first cell is between them.
fn columns_of(text: &str, left: u16, (start, end): (u16, u16)) -> String {
    let mut col = left;
    let mut out = String::new();
    for grapheme in text.graphemes(true) {
        if col > end {
            break;
        }
        if col >= start {
            out.push_str(grapheme);
        }
        col = col.saturating_add(u16::try_from(grapheme.width().max(1)).unwrap_or(1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window of three rows drawn at 2,1, ten wide.
    fn drawn() -> (Buffer, Shown, Rect) {
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 6));
        let area = Rect::new(2, 1, 10, 3);
        buf.set_string(2, 1, "a kobold", ratatui::style::Style::new());
        buf.set_string(2, 2, "日本 growl", ratatui::style::Style::new());
        buf.set_string(2, 3, "at you", ratatui::style::Style::new());
        let mut shown = Shown::default();
        shown.keep(4, area, &buf);
        (buf, shown, area)
    }

    /// From where it was pressed to where it is, across rows, in reading
    /// order whichever way it was dragged; the spaces at the rows' ends
    /// left off, a wide character read once.
    #[test]
    fn the_text_chosen_runs_as_a_reader_reads() {
        let (_, shown, area) = drawn();
        assert_eq!(shown.window_at((5, 2)), Some((4, area)));
        assert_eq!(shown.window_at((1, 2)), None, "outside");
        let mut selection = Selection::new(4, area, (4, 1));
        assert!(!selection.dragged(), "a click");
        selection.reach((5, 3));
        assert!(selection.dragged());
        assert_eq!(shown.text(&selection), "kobold\n日本 growl\nat y");
        let mut back = Selection::new(4, area, (5, 3));
        back.reach((4, 1));
        assert_eq!(shown.text(&back), shown.text(&selection), "dragged back");
        let mut within = Selection::new(4, area, (4, 2));
        within.reach((7, 2));
        assert_eq!(
            shown.text(&within),
            "本 g",
            "from the wide character's first cell"
        );
        let mut past = Selection::new(4, area, (2, 3));
        past.reach((50, 50));
        assert_eq!(past.to, (11, 3), "kept inside the window");
        assert_eq!(shown.text(&past), "at you");
    }

    /// What is chosen is drawn on the selection colour, and nothing else.
    #[test]
    fn what_is_chosen_is_drawn_on_the_selection_colour() {
        let (mut buf, _, area) = drawn();
        let colors = Colors::default();
        let mut selection = Selection::new(4, area, (9, 1));
        selection.reach((3, 2));
        selection.paint(&mut buf, &colors);
        let ground = colors.color(Token::Selection);
        assert_eq!(buf[(9, 1)].bg, ground);
        assert_eq!(buf[(11, 1)].bg, ground, "the rest of the first row");
        assert_eq!(buf[(2, 2)].bg, ground);
        assert_eq!(buf[(3, 2)].bg, ground);
        assert_ne!(buf[(4, 2)].bg, ground, "not past the mouse");
        assert_ne!(buf[(8, 1)].bg, ground, "not before the press");
        assert_ne!(buf[(2, 3)].bg, ground, "not the row after");
    }
}
