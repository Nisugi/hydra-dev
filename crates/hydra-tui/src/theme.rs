//! The theme's colours as a terminal draws them: each meaning's colour
//! (`Token`) as 24-bit colour, and a run of the game's text in the colour
//! the windows give it.

use hydra_ui::StyledRun;
use hydra_ui::run_token;
use hydra_ui::theme::{Palette, Rgb, Token, parse_hex};
use ratatui::style::{Color, Modifier, Style};

/// The colours a screen is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    palette: Palette,
}

impl Default for Colors {
    fn default() -> Self {
        Self::of(
            hydra_ui::theme::Themes::built_in()
                .outfit(hydra_ui::theme::Theme::DEFAULT)
                .unwrap_or_default()
                .palette,
        )
    }
}

/// `rgb` as the terminal's colour.
#[must_use]
pub const fn rgb([red, green, blue]: Rgb) -> Color {
    Color::Rgb(red, green, blue)
}

impl Colors {
    /// The colours of `palette`.
    #[must_use]
    pub const fn of(palette: Palette) -> Self {
        Self { palette }
    }

    /// The palette drawn from.
    #[must_use]
    pub const fn palette(&self) -> &Palette {
        &self.palette
    }

    /// `token`'s colour.
    #[must_use]
    pub fn color(&self, token: Token) -> Color {
        rgb(self.palette.get(token))
    }

    /// Text in `token`'s colour on the canvas.
    #[must_use]
    pub fn text(&self, token: Token) -> Style {
        Style::new()
            .fg(self.color(token))
            .bg(self.color(Token::Canvas))
    }

    /// The screen's ground and plain text.
    #[must_use]
    pub fn canvas(&self) -> Style {
        self.text(Token::Text)
    }

    /// Text that is there to be read past: hints, what is off.
    #[must_use]
    pub fn muted(&self) -> Style {
        self.text(Token::Muted)
    }

    /// A border, and a focused one.
    #[must_use]
    pub fn border(&self, focused: bool) -> Style {
        if focused {
            self.text(Token::Accent)
        } else {
            self.text(Token::Line)
        }
    }

    /// What is chosen in a list: drawn on the selection colour.
    #[must_use]
    pub fn chosen(&self) -> Style {
        Style::new()
            .fg(self.color(Token::Text))
            .bg(self.color(Token::Selection))
    }

    /// `run` as the windows colour it: its own colour, else its meaning's
    /// (a creature, a link, a preset), else the text's; its own ground; bold
    /// as the game marked it. A link is underlined, so it reads as one.
    #[must_use]
    pub fn run(&self, run: &StyledRun) -> Style {
        let fg = run
            .color
            .as_deref()
            .and_then(parse_hex)
            .unwrap_or_else(|| self.palette.get(run_token(run).unwrap_or(Token::Text)));
        let bg = run
            .background
            .as_deref()
            .and_then(parse_hex)
            .unwrap_or_else(|| self.palette.get(Token::Canvas));
        let mut style = Style::new().fg(rgb(fg)).bg(rgb(bg));
        if run.bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        if run.link.is_some() {
            style = style.add_modifier(Modifier::UNDERLINED);
        }
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run's own colour wins; a creature is the creature's colour, bold;
    /// a link is underlined.
    #[test]
    fn a_run_is_coloured_as_the_windows_colour_it() {
        let colors = Colors::default();
        let own = StyledRun {
            color: Some("#102030".to_owned()),
            ..StyledRun::plain("gold")
        };
        assert_eq!(colors.run(&own).fg, Some(Color::Rgb(0x10, 0x20, 0x30)));
        let creature = StyledRun {
            bold: true,
            ..StyledRun::plain("a kobold")
        };
        let style = colors.run(&creature);
        assert_eq!(style.fg, Some(colors.color(Token::Creature)));
        assert!(style.add_modifier.contains(Modifier::BOLD));
        let link = StyledRun {
            link: Some(hydra_ui::RunLink::Command {
                command: "look".to_owned(),
            }),
            ..StyledRun::plain("look")
        };
        assert!(
            colors
                .run(&link)
                .add_modifier
                .contains(Modifier::UNDERLINED)
        );
    }
}
