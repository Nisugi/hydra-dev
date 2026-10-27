//! Finding words in a window of text: Ctrl+F, then F3 and Shift+F3 for the
//! next and the one before.
//!
//! The find line opens at the foot of the window in use when it is text, or
//! of the story when it is not, and takes the command line's keys while it
//! is open. The lines that hold what is typed, whatever its case, are found
//! and what they hold is marked, the current one's in the accent. The
//! current one counts from the newest, so the first found is the latest
//! said: F3, and Enter in the line, go back to the one found before it;
//! Shift+F3 and Shift+Enter forward again. The window is brought to the
//! current one each time it moves. The line says which it is, `2 of 11`.
//! Escape closes it.

use hydra_ui::theme::Token;
use hydra_ui::widget::Widget;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_width::UnicodeWidthStr;

use crate::edit::{Edited, LineEdit};
use crate::hits::Hits;
use crate::text::{Line, Piece, Scroll, draw_lines, draw_row, plain};
use crate::theme::Colors;
use crate::widgets::{Drawn, Seen, text_lines};
use crate::wire::{Key, Mods};

/// The find line, while it is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Find {
    /// The window looked through, by its place in the layout.
    pub window: usize,
    /// What is looked for, as typed.
    line: LineEdit,
    /// Which line found is current, from the newest: 0 is the latest.
    current: usize,
    /// The window is to be brought to the current line when next drawn.
    go: bool,
    /// How many lines held it when last drawn.
    found: usize,
}

/// What a key did to the find line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyed {
    /// It took the key.
    Took,
    /// It closed.
    Closed,
    /// It is not the find line's key.
    Not,
}

impl Find {
    /// A find line over window `window`, nothing typed yet.
    #[must_use]
    pub fn new(window: usize) -> Self {
        Self {
            window,
            line: LineEdit::default(),
            current: 0,
            go: false,
            found: 0,
        }
    }

    /// What is looked for, as typed.
    #[must_use]
    pub fn query(&self) -> &str {
        self.line.text()
    }

    /// How many lines held it when last drawn.
    #[must_use]
    pub const fn found(&self) -> usize {
        self.found
    }

    /// Which line found is current, from the newest: 0 is the latest.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// To the line found before the current one (`older`), or after it;
    /// the window brought to it.
    pub fn step(&mut self, older: bool) {
        self.current = if older {
            (self.current + 1).min(self.found.saturating_sub(1))
        } else {
            self.current.saturating_sub(1)
        };
        self.go = true;
    }

    /// `key` pressed while the line is open: Escape closes it, Enter steps
    /// back (Shift+Enter forward), and the editing keys edit what is looked
    /// for, the latest found then current.
    pub fn key(&mut self, key: &Key) -> Keyed {
        match key.name.as_str() {
            "Escape" => Keyed::Closed,
            "Enter" | "NumpadEnter" if !key.mods.commands() => {
                self.step(!key.mods.has(Mods::SHIFT));
                Keyed::Took
            }
            _ => match self.line.key(key) {
                Edited::Changed => {
                    self.current = 0;
                    self.go = true;
                    Keyed::Took
                }
                Edited::Moved => Keyed::Took,
                Edited::Not => Keyed::Not,
            },
        }
    }

    /// `text` pasted into what is looked for.
    pub fn paste(&mut self, text: &str) {
        self.line.insert(text);
        self.current = 0;
        self.go = true;
    }

    /// Draw `widget`, the window looked through, in `area`, scrolled as
    /// `scroll` says: what it finds marked, and `scroll` moved to bring the
    /// current line into the window's middle when the line moved to it.
    /// `None`, nothing drawn, for a widget that is not text.
    pub fn draw(
        &mut self,
        widget: &Widget,
        buf: &mut Buffer,
        area: Rect,
        (seen, hits): (&Seen<'_>, &mut Hits),
        scroll: &mut Scroll,
    ) -> Option<Drawn> {
        let mut lines = text_lines(widget, seen)?;
        let query = self.line.text().to_lowercase();
        let found = found_in(&lines, &query);
        self.found = found.len();
        self.current = self.current.min(self.found.saturating_sub(1));
        let current = found
            .len()
            .checked_sub(self.current + 1)
            .map(|at| found[at]);
        if std::mem::take(&mut self.go)
            && let Some(at) = current
        {
            *scroll = brought_to(&lines, at, area.height);
        }
        let colors = seen.colors;
        for at in found {
            let mark = if Some(at) == current {
                Style::new()
                    .fg(colors.color(Token::Canvas))
                    .bg(colors.color(Token::Accent))
            } else {
                Style::new().bg(colors.color(Token::Selection))
            };
            let line = &mut lines[at].1;
            *line = marked(line, &spans(&plain(line), &query), mark);
        }
        let linked = seen.own.then_some(seen.seat);
        Some(Drawn {
            below: draw_lines(buf, area, &lines, *scroll, hits, linked),
        })
    }

    /// The line drawn at `x`, `y`, `width` wide: what is looked for, and
    /// which line found is current of how many. Where the cursor goes.
    pub fn draw_line(
        &self,
        buf: &mut Buffer,
        (x, y, width): (u16, u16, u16),
        colors: &Colors,
    ) -> (u16, u16) {
        let ground = colors.color(Token::Inset);
        let plain_style = colors.text(Token::Text).bg(ground);
        buf.set_style(Rect::new(x, y, width, 1), plain_style);
        let count = if self.line.text().trim().is_empty() {
            String::new()
        } else if self.found == 0 {
            " none ".to_owned()
        } else {
            format!(" {} of {} ", self.current + 1, self.found)
        };
        let count_width = u16::try_from(count.width()).unwrap_or(0);
        let took = draw_row(
            buf,
            (x, y, width),
            &[Piece::new(" Find: ", colors.text(Token::Accent).bg(ground))],
            &mut Hits::default(),
            None,
        );
        let room = width.saturating_sub(took + count_width + 1);
        let (shown, at) = self.line.shown(usize::from(room));
        draw_row(
            buf,
            (x + took, y, room),
            &[Piece::new(shown, plain_style)],
            &mut Hits::default(),
            None,
        );
        if count_width > 0 && width > took + count_width {
            draw_row(
                buf,
                (x + width - count_width, y, count_width),
                &[Piece::new(count, colors.text(Token::Muted).bg(ground))],
                &mut Hits::default(),
                None,
            );
        }
        (x + took + u16::try_from(at).unwrap_or(0), y)
    }
}

/// The places among `lines` of those that hold `query`, lower case, oldest
/// first; none for nothing looked for.
#[must_use]
pub fn found_in(lines: &[(u64, Line)], query: &str) -> Vec<usize> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    lines
        .iter()
        .enumerate()
        .filter(|(_, (_, line))| plain(line).to_lowercase().contains(query))
        .map(|(at, _)| at)
        .collect()
}

/// The scroll that shows the line at `at` among `lines` in the middle of a
/// window `height` rows tall, or follows the newest when it is among them.
fn brought_to(lines: &[(u64, Line)], at: usize, height: u16) -> Scroll {
    let foot = (at + usize::from(height / 2)).min(lines.len().saturating_sub(1));
    Scroll {
        at: (foot + 1 < lines.len()).then(|| lines[foot].0),
    }
}

/// Where in `text` it holds `query`, lower case: each place's byte range,
/// whatever the case of the text.
#[must_use]
pub fn spans(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    // The text in lower case, each of its bytes with where in `text` the
    // character it came from begins.
    let mut lower = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len() + 1);
    for (at, c) in text.char_indices() {
        for low in c.to_lowercase() {
            let before = lower.len();
            lower.push(low);
            from.extend(std::iter::repeat_n(at, lower.len() - before));
        }
    }
    from.push(text.len());
    lower
        .match_indices(query)
        .map(|(start, hit)| (from[start], from[start + hit.len()]))
        .filter(|(start, end)| start < end)
        .collect()
}

/// `line` with the text in `spans` (byte ranges of its text) drawn with
/// `mark` over its own style; its links kept.
#[must_use]
pub fn marked(line: &[Piece], spans: &[(usize, usize)], mark: Style) -> Line {
    let mut out = Vec::with_capacity(line.len() + spans.len() * 2);
    let mut offset = 0;
    for piece in line {
        let (start, end) = (offset, offset + piece.text.len());
        offset = end;
        let mut cut = start;
        for &(from, to) in spans {
            let (from, to) = (from.max(cut), to.min(end));
            if from >= to {
                continue;
            }
            if from > cut {
                out.push(Piece {
                    text: piece.text[cut - start..from - start].to_owned(),
                    ..piece.clone()
                });
            }
            out.push(Piece {
                text: piece.text[from - start..to - start].to_owned(),
                style: piece.style.patch(mark),
                ..piece.clone()
            });
            cut = to;
        }
        if cut < end {
            out.push(Piece {
                text: piece.text[cut - start..].to_owned(),
                ..piece.clone()
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use hydra_ui::RunLink;

    use super::*;

    fn lines(texts: &[&str]) -> Vec<(u64, Line)> {
        texts
            .iter()
            .enumerate()
            .map(|(at, text)| (at as u64 + 100, vec![Piece::new(*text, Style::new())]))
            .collect()
    }

    /// Lines are found whatever their case; nothing looked for finds
    /// nothing.
    #[test]
    fn lines_are_found_whatever_their_case() {
        let lines = lines(&["A kobold growls.", "You swing.", "The KOBOLD dies."]);
        assert_eq!(found_in(&lines, "kobold"), [0, 2]);
        assert!(found_in(&lines, "  ").is_empty());
        assert!(found_in(&lines, "troll").is_empty());
        assert_eq!(spans("A Kobold, a kobold", "kobold"), [(2, 8), (12, 18)]);
        assert_eq!(
            spans("Éa éa", "éa"),
            [(0, 3), (4, 7)],
            "past a letter of two bytes"
        );
    }

    /// What is found is marked across the pieces it falls in, a link kept
    /// with its words.
    #[test]
    fn what_is_found_is_marked_across_pieces() {
        let link = Some(RunLink::Command {
            command: "look".to_owned(),
        });
        let pieces = vec![
            Piece::new("You see a kob", Style::new()),
            Piece::linked("old here", Style::new(), link.clone()),
        ];
        let mark = Style::new().bg(ratatui::style::Color::Red);
        let marked = marked(&pieces, &spans(&plain(&pieces), "kobold"), mark);
        let texts: Vec<&str> = marked.iter().map(|piece| piece.text.as_str()).collect();
        assert_eq!(texts, ["You see a ", "kob", "old", " here"]);
        assert_eq!(marked[1].style.bg, Some(ratatui::style::Color::Red));
        assert_eq!(marked[2].link, link, "the link stays");
        assert_eq!(marked[3].style.bg, None);
        assert_eq!(plain(&marked), plain(&pieces));
    }

    /// The first found is the latest; F3 goes back, never past the oldest,
    /// and Shift+F3 forward, never past the latest; Escape closes the line.
    #[test]
    fn stepping_goes_back_from_the_latest() {
        let mut find = Find::new(0);
        for c in "Kobold".chars() {
            assert_eq!(find.key(&Key::typing(c)), Keyed::Took);
        }
        assert_eq!(find.query(), "Kobold");
        find.found = 3;
        find.step(true);
        find.step(true);
        find.step(true);
        assert_eq!(find.current(), 2, "no older than the oldest");
        find.step(false);
        assert_eq!(find.current(), 1);
        let shift_enter = Key {
            name: "Enter".to_owned(),
            text: None,
            mods: Mods(Mods::SHIFT),
        };
        assert_eq!(find.key(&shift_enter), Keyed::Took);
        assert_eq!(find.key(&shift_enter), Keyed::Took);
        assert_eq!(find.current(), 0, "no newer than the latest");
        assert_eq!(find.key(&Key::named("F3")), Keyed::Not, "the keybinds'");
        assert_eq!(find.key(&Key::named("Escape")), Keyed::Closed);
    }

    /// Drawn, the window is brought to the current line, held a half
    /// window below it, and its words marked; the line says which it is.
    #[test]
    fn the_window_is_brought_to_what_is_found() {
        let mut story = hydra_ui::Story::default();
        for n in 0..40 {
            story.push(hydra_ui::Shown::Game(vec![hydra_ui::StyledRun::plain(
                &format!("line {n}"),
            )]));
        }
        let colors = Colors::default();
        let seen = Seen {
            seat: 1,
            own: true,
            who: None,
            story: &story,
            snapshot: None,
            colors: &colors,
            open: &[],
            hydra: false,
            seated: None,
            times: crate::layout::vellum_schema::TimeFormat::default(),
        };
        let area = Rect::new(0, 0, 30, 6);
        let mut buf = Buffer::empty(area);
        let mut find = Find::new(0);
        for c in "LINE 1".chars() {
            find.key(&Key::typing(c));
        }
        let mut scroll = Scroll::default();
        let draw = |find: &mut Find, buf: &mut Buffer, scroll: &mut Scroll| {
            find.draw(
                &Widget::Story,
                buf,
                area,
                (&seen, &mut Hits::default()),
                scroll,
            )
        };
        draw(&mut find, &mut buf, &mut scroll);
        // line 1 and 10 to 19: the latest, 19, is current.
        assert_eq!(find.found(), 11);
        let numbers: Vec<u64> = text_lines(&Widget::Story, &seen)
            .expect("text")
            .iter()
            .map(|(n, _)| *n)
            .collect();
        let at = |n: usize| Some(numbers[n]);
        assert_eq!(scroll.at, at(19 + 3), "held three lines below line 19");
        let row = |buf: &Buffer, y: u16| -> String {
            (0..30).map(|x| buf[(x, y)].symbol().to_owned()).collect()
        };
        let middle = (0..6)
            .find(|y| row(&buf, *y).contains("line 19"))
            .expect("line 19 shows");
        let x = u16::try_from(row(&buf, middle).find("line 19").expect("there")).expect("fits");
        assert_eq!(
            buf[(x, middle)].bg,
            colors.color(Token::Accent),
            "the current one marked in the accent"
        );
        find.step(true);
        draw(&mut find, &mut buf, &mut scroll);
        assert_eq!(scroll.at, at(18 + 3), "back to line 18");
        let mut line = Buffer::empty(Rect::new(0, 0, 30, 1));
        find.draw_line(&mut line, (0, 0, 30), &colors);
        assert!(row(&line, 0).contains("2 of 11"), "{:?}", row(&line, 0));
    }
}
