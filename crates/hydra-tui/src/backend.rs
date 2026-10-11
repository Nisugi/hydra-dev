//! A screen drawn into bytes: the escape sequences a terminal writes to show
//! it, gathered for the wire rather than written to a console.
//!
//! Hydra draws a terminal's screen in its own process, which may have no
//! console at all; the terminal is elsewhere and only writes what it is
//! sent. So every cell is said in ANSI -- the cursor moved, the colours
//! set as 24-bit, the text -- and the size is what the terminal last said.
//! Each frame is one synchronized update, so the terminal shows it whole.

use std::io;

use ratatui::backend::{Backend, ClearType, WindowSize};
use ratatui::buffer::Cell;
use ratatui::layout::{Position, Size};
use ratatui::style::{Color, Modifier};
use unicode_width::UnicodeWidthStr;

/// A terminal's screen as bytes to send it.
#[derive(Debug)]
pub struct Wire {
    /// What is drawn since last taken.
    out: Vec<u8>,
    /// The terminal's size, as it said.
    size: Size,
    /// Where the cursor is put.
    cursor: Position,
    /// Where the terminal's own cursor is after the last write, when known.
    at: Option<(u16, u16)>,
    /// The colours and modifiers in force after the last write.
    pen: Option<(Color, Color, Modifier)>,
}

impl Wire {
    /// A screen `size` big.
    #[must_use]
    pub const fn new(size: Size) -> Self {
        Self {
            out: Vec::new(),
            size,
            cursor: Position { x: 0, y: 0 },
            at: None,
            pen: None,
        }
    }

    /// The terminal is now `size` big.
    pub const fn resize(&mut self, size: Size) {
        self.size = size;
        self.at = None;
    }

    /// What was drawn since last taken, wrapped as one update; empty when
    /// nothing was.
    pub fn take(&mut self) -> Vec<u8> {
        if self.out.is_empty() {
            return Vec::new();
        }
        let mut frame = b"\x1b[?2026h".to_vec();
        frame.append(&mut self.out);
        frame.extend_from_slice(b"\x1b[?2026l");
        frame
    }

    fn write(&mut self, text: &str) {
        self.out.extend_from_slice(text.as_bytes());
    }

    /// Move the terminal's cursor to `x`, `y`, unless it is there.
    fn go(&mut self, x: u16, y: u16) {
        if self.at != Some((x, y)) {
            self.write(&format!("\x1b[{};{}H", y + 1, x + 1));
            self.at = Some((x, y));
        }
    }

    /// Set the pen to `fg`, `bg` and `modifier`, saying only what changed.
    fn pen(&mut self, fg: Color, bg: Color, modifier: Modifier) {
        if self.pen == Some((fg, bg, modifier)) {
            return;
        }
        let (was_fore, was_back, was_modifier) =
            self.pen
                .unwrap_or((Color::Reset, Color::Reset, Modifier::empty()));
        let mut codes: Vec<String> = Vec::new();
        let (mut fg_set, mut bg_set) = (was_fore == fg, was_back == bg);
        if self.pen.is_none() || !was_modifier.difference(modifier).is_empty() {
            // A modifier taken off: start over from nothing.
            codes.push("0".to_owned());
            fg_set = fg == Color::Reset;
            bg_set = bg == Color::Reset;
            push_modifiers(&mut codes, modifier);
        } else {
            push_modifiers(&mut codes, modifier.difference(was_modifier));
        }
        if !fg_set {
            codes.push(color(fg, true));
        }
        if !bg_set {
            codes.push(color(bg, false));
        }
        if !codes.is_empty() {
            self.write(&format!("\x1b[{}m", codes.join(";")));
        }
        self.pen = Some((fg, bg, modifier));
    }
}

/// The SGR codes that turn on each of `modifier`'s.
fn push_modifiers(codes: &mut Vec<String>, modifier: Modifier) {
    for (bit, code) in [
        (Modifier::BOLD, "1"),
        (Modifier::DIM, "2"),
        (Modifier::ITALIC, "3"),
        (Modifier::UNDERLINED, "4"),
        (Modifier::SLOW_BLINK, "5"),
        (Modifier::RAPID_BLINK, "6"),
        (Modifier::REVERSED, "7"),
        (Modifier::HIDDEN, "8"),
        (Modifier::CROSSED_OUT, "9"),
    ] {
        if modifier.contains(bit) {
            codes.push(code.to_owned());
        }
    }
}

/// The SGR code for `color` as the foreground, or the background.
fn color(color: Color, fore: bool) -> String {
    let base = if fore { 30 } else { 40 };
    let named = |n: u8| (base + u16::from(n)).to_string();
    let bright = |n: u8| (base + 60 + u16::from(n)).to_string();
    match color {
        Color::Reset => (base + 9).to_string(),
        Color::Black => named(0),
        Color::Red => named(1),
        Color::Green => named(2),
        Color::Yellow => named(3),
        Color::Blue => named(4),
        Color::Magenta => named(5),
        Color::Cyan => named(6),
        Color::Gray => named(7),
        Color::DarkGray => bright(0),
        Color::LightRed => bright(1),
        Color::LightGreen => bright(2),
        Color::LightYellow => bright(3),
        Color::LightBlue => bright(4),
        Color::LightMagenta => bright(5),
        Color::LightCyan => bright(6),
        Color::White => bright(7),
        Color::Indexed(n) => format!("{};5;{n}", base + 8),
        Color::Rgb(r, g, b) => format!("{};2;{r};{g};{b}", base + 8),
    }
}

impl Backend for Wire {
    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        for (x, y, cell) in content {
            self.go(x, y);
            self.pen(cell.fg, cell.bg, cell.modifier);
            let symbol = cell.symbol();
            let symbol = if symbol.is_empty() { " " } else { symbol };
            self.write(symbol);
            let width = u16::try_from(symbol.width().max(1)).unwrap_or(1);
            self.at = Some((x.saturating_add(width), y));
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.write("\x1b[?25l");
        Ok(())
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.write("\x1b[?25h");
        Ok(())
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        let position = position.into();
        self.cursor = position;
        self.at = None;
        self.go(position.x, position.y);
        Ok(())
    }

    fn clear(&mut self) -> io::Result<()> {
        self.write("\x1b[0m\x1b[2J");
        self.pen = None;
        self.at = None;
        Ok(())
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        match clear_type {
            ClearType::All => self.clear(),
            ClearType::AfterCursor => {
                self.write("\x1b[0J");
                Ok(())
            }
            ClearType::BeforeCursor => {
                self.write("\x1b[1J");
                Ok(())
            }
            ClearType::CurrentLine => {
                self.write("\x1b[2K");
                Ok(())
            }
            ClearType::UntilNewLine => {
                self.write("\x1b[0K");
                Ok(())
            }
        }
    }

    fn size(&self) -> io::Result<Size> {
        Ok(self.size)
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        Ok(WindowSize {
            columns_rows: self.size,
            pixels: Size::default(),
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::style::{Style, Stylize};
    use ratatui::text::Span;

    use super::*;

    /// A frame says where each cell goes, its colours as 24-bit, and its
    /// text; the next says only what changed.
    #[test]
    fn a_frame_says_its_cells_and_the_next_only_what_changed() {
        let mut terminal = Terminal::new(Wire::new(Size::new(4, 1))).expect("made");
        terminal
            .draw(|frame| {
                let style = Style::new().fg(Color::Rgb(255, 0, 0)).bold();
                frame.render_widget(Span::styled("hi", style), frame.area());
            })
            .expect("drawn");
        let first = String::from_utf8(terminal.backend_mut().take()).expect("text");
        assert!(first.starts_with("\x1b[?2026h"), "{first:?}");
        assert!(first.contains("\x1b[1;1H"), "{first:?}");
        assert!(first.contains("38;2;255;0;0"), "{first:?}");
        assert!(first.contains("hi"), "{first:?}");
        terminal
            .draw(|frame| {
                let style = Style::new().fg(Color::Rgb(255, 0, 0)).bold();
                frame.render_widget(Span::styled("ho", style), frame.area());
            })
            .expect("drawn");
        let second = String::from_utf8(terminal.backend_mut().take()).expect("text");
        assert!(second.contains("\x1b[1;2Ho"), "{second:?}");
        assert!(!second.contains('h'.to_string().as_str()) || !second.contains("hi"));
        terminal.draw(|_| {}).expect("drawn");
        let third = terminal.backend_mut().take();
        // Cleared to nothing: only what was there changes.
        assert!(!third.is_empty());
        assert!(terminal.backend_mut().take().is_empty(), "taken");
    }

    /// The size is the terminal's, as it said; told another, the screen is
    /// drawn afresh at it.
    #[test]
    fn the_size_is_the_terminals() {
        let mut wire = Wire::new(Size::new(80, 24));
        assert_eq!(wire.size().expect("size"), Size::new(80, 24));
        wire.resize(Size::new(100, 30));
        assert_eq!(wire.size().expect("size"), Size::new(100, 30));
    }
}
