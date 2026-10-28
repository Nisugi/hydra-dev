//! Work mode: the terminal's screen covered, so that a glance at it shows a
//! terminal at work and nothing of the game.
//!
//! `.work` typed on a character's screen covers it; `.work off`, or `.work`
//! again, lifts the cover. `.work on` covers and `.work off` lifts, for a
//! key bound to one or the other. While covered, nothing of the game is
//! drawn, no menu or editor opens, the mouse does nothing, and the title is
//! a shell's; the command line is still the command line, drawn after a
//! shell's prompt, so what is typed goes to the game as always, and the
//! characters play on.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::edit::LineEdit;
use crate::hits::Hits;
use crate::text::{Piece, draw_row};

/// What `.work` asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// Cover the screen.
    On,
    /// Lift the cover.
    Off,
    /// Whichever it is not.
    Toggle,
}

/// What `.work help` says.
pub const HELP: &str = "work: cover this terminal's screen so it shows a shell at work and \
    nothing of the game, or lift the cover; work on, work off: one or the other. What is \
    typed still goes to the game.";

/// The words after `.work`, read.
pub fn asked(rest: &str) -> Result<Asked, String> {
    match rest.trim().to_ascii_lowercase().as_str() {
        "" | "toggle" => Ok(Asked::Toggle),
        "on" => Ok(Asked::On),
        "off" => Ok(Asked::Off),
        _ => Err(HELP.to_owned()),
    }
}

/// The title the terminal shows while covered.
pub const TITLE: &str = "Windows PowerShell";

/// The prompt the command line is drawn after while covered.
pub const PROMPT: &str = "PS C:\\> ";

/// The cover, drawn over the whole of `area`: a shell's dark screen, with
/// the command line `input` after the prompt on its last row. Where the
/// cursor goes.
pub fn draw(buf: &mut Buffer, area: Rect, input: &LineEdit) -> Option<(u16, u16)> {
    let style = Style::default().fg(Color::Rgb(204, 204, 204)).bg(Color::Rgb(12, 12, 12));
    buf.set_style(area, style);
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            buf[(x, y)].set_symbol(" ");
        }
    }
    if area.height == 0 || area.width == 0 {
        return None;
    }
    let y = area.y + area.height - 1;
    let took = draw_row(
        buf,
        (area.x, y, area.width),
        &[Piece::new(PROMPT.to_owned(), style)],
        &mut Hits::default(),
        None,
    );
    let width = area.width.saturating_sub(took + 1);
    let (shown, at) = input.shown(usize::from(width));
    draw_row(
        buf,
        (area.x + took, y, width),
        &[Piece::new(shown, style)],
        &mut Hits::default(),
        None,
    );
    let at = u16::try_from(at).unwrap_or(u16::MAX);
    Some((area.x + took + at.min(width), y))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `.work` toggles, `on` and `off` say which, anything else is the help.
    #[test]
    fn the_words_are_read() {
        assert_eq!(asked(""), Ok(Asked::Toggle));
        assert_eq!(asked(" ON "), Ok(Asked::On));
        assert_eq!(asked("off"), Ok(Asked::Off));
        assert_eq!(asked("please"), Err(HELP.to_owned()));
    }

    /// The cover is blank but for the prompt and what is typed, and the
    /// cursor sits after what is typed.
    #[test]
    fn the_cover_shows_the_prompt_and_the_typing() {
        let area = Rect::new(0, 0, 40, 5);
        let mut buf = Buffer::empty(area);
        let mut input = LineEdit::default();
        input.insert("look");
        let cursor = draw(&mut buf, area, &input);
        let row = |y: u16| -> String { (0..40).map(|x| buf[(x, y)].symbol().to_owned()).collect() };
        for y in 0..4 {
            assert_eq!(row(y).trim(), "", "row {y} is blank");
        }
        assert_eq!(row(4).trim_end(), "PS C:\\> look");
        assert_eq!(cursor, Some((12, 4)));
    }
}
