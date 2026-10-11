//! Text as a window shows it: lines of styled pieces, wrapped at words to
//! the window's width, the newest at the foot; scrolled back by whole lines,
//! held where they were while new ones come in below; each link's cells
//! kept for a click to find.

use hydra_ui::RunLink;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::hits::{Hits, Target};

/// A piece of a line: its text, how it is drawn, and its link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The text.
    pub text: String,
    /// How it is drawn.
    pub style: Style,
    /// What a click on it does.
    pub link: Option<RunLink>,
    /// Its link's command is one of Hydra's own, sent with the command
    /// symbol before it, not checked as the game's.
    pub own: bool,
}

impl Piece {
    /// `text` drawn as `style`, no link.
    #[must_use]
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Self {
            text: text.into(),
            style,
            link: None,
            own: false,
        }
    }

    /// `text` drawn as `style`, a link doing `link`.
    #[must_use]
    pub fn linked(text: impl Into<String>, style: Style, link: Option<RunLink>) -> Self {
        Self {
            text: text.into(),
            style,
            link,
            own: false,
        }
    }
}

/// A line of pieces.
pub type Line = Vec<Piece>;

/// The text of `line`, as a reader would copy it.
#[must_use]
pub fn plain(line: &[Piece]) -> String {
    line.iter().map(|piece| piece.text.as_str()).collect()
}

/// `line` wrapped to `width` columns: at the spaces between words, a word
/// wider than the line broken where it must; a space a row would begin
/// with is left out.
#[must_use]
pub fn wrap(line: &[Piece], width: u16) -> Vec<Line> {
    let width = usize::from(width.max(1));
    // Every grapheme, with its piece and its width.
    let cells: Vec<(&str, usize, usize)> = line
        .iter()
        .enumerate()
        .flat_map(|(at, piece)| {
            piece
                .text
                .graphemes(true)
                .map(move |g| (g, at, if g == "\t" { 1 } else { g.width() }))
        })
        .collect();
    let mut rows: Vec<Vec<(&str, usize)>> = Vec::new();
    let mut row: Vec<(&str, usize)> = Vec::new();
    let mut used = 0;
    let mut at = 0;
    let space = |g: &str| g.chars().all(char::is_whitespace);
    while at < cells.len() {
        let (g, piece, w) = cells[at];
        if space(g) {
            if used + w <= width {
                row.push((if g == "\t" { " " } else { g }, piece));
                used += w;
            } else {
                rows.push(std::mem::take(&mut row));
                used = 0;
            }
            at += 1;
            continue;
        }
        let end = cells[at..]
            .iter()
            .position(|(g, _, _)| space(g))
            .map_or(cells.len(), |n| at + n);
        let word: usize = cells[at..end].iter().map(|(_, _, w)| w).sum();
        if used > 0 && used + word > width {
            // The row's trailing spaces go with it.
            while row.last().is_some_and(|(g, _)| space(g)) {
                row.pop();
            }
            rows.push(std::mem::take(&mut row));
            used = 0;
        }
        for &(g, piece, w) in &cells[at..end] {
            if used > 0 && used + w > width {
                rows.push(std::mem::take(&mut row));
                used = 0;
            }
            row.push((g, piece));
            used += w;
        }
        at = end;
    }
    rows.push(row);
    rows.into_iter()
        .map(|row| {
            let mut pieces: Line = Vec::new();
            for (g, piece) in row {
                let from = &line[piece];
                match pieces.last_mut() {
                    Some(last)
                        if last.style == from.style
                            && last.link == from.link
                            && last.own == from.own =>
                    {
                        last.text.push_str(g);
                    }
                    _ => pieces.push(Piece {
                        text: g.to_owned(),
                        ..from.clone()
                    }),
                }
            }
            pieces
        })
        .collect()
}

/// Draw `row` at `x`, `y`, no wider than `width`, its links kept in `hits`
/// as `seat`'s; the columns it took.
pub fn draw_row(
    buf: &mut Buffer,
    (x, y, width): (u16, u16, u16),
    row: &[Piece],
    hits: &mut Hits,
    seat: Option<u32>,
) -> u16 {
    let mut col = 0u16;
    for piece in row {
        if col >= width {
            break;
        }
        let (end_x, _) = buf.set_stringn(
            x + col,
            y,
            &piece.text,
            usize::from(width - col),
            piece.style,
        );
        let took = end_x.saturating_sub(x + col);
        if let (Some(link), Some(seat)) = (&piece.link, seat)
            && took > 0
        {
            let target = match link {
                RunLink::Command { command } if piece.own => Target::Hydra {
                    seat,
                    command: command.clone(),
                },
                _ => Target::Link {
                    seat,
                    link: link.clone(),
                },
            };
            hits.add(Rect::new(x + col, y, took, 1), target);
        }
        col += took;
    }
    col
}

/// Where a window of lines is scrolled: following the newest, or held with
/// the line numbered `at` at its foot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    /// The line held at the foot; `None` follows the newest.
    pub at: Option<u64>,
}

impl Scroll {
    /// Whether it follows the newest line.
    #[must_use]
    pub const fn following(self) -> bool {
        self.at.is_none()
    }

    /// Back toward older lines by `by`, among lines numbered `first` to
    /// `last`.
    pub fn back(&mut self, by: u64, (first, last): (u64, u64)) {
        let at = self.at.unwrap_or(last);
        self.at = Some(at.saturating_sub(by).max(first));
    }

    /// Forward toward the newest by `by`, following it once there.
    pub fn forward(&mut self, by: u64, last: u64) {
        if let Some(at) = self.at {
            let to = at + by;
            self.at = (to < last).then_some(to);
        }
    }

    /// Back to the oldest line kept.
    pub const fn top(&mut self, first: u64) {
        self.at = Some(first);
    }

    /// Following the newest again.
    pub const fn bottom(&mut self) {
        self.at = None;
    }
}

/// Draw `lines` -- each with its number, oldest first -- in `area`, the
/// newest at the foot or the one `scroll` holds there; their links kept in
/// `hits` as `seat`'s. How many lines are below what is shown.
pub fn draw_lines(
    buf: &mut Buffer,
    area: Rect,
    lines: &[(u64, Line)],
    scroll: Scroll,
    hits: &mut Hits,
    seat: Option<u32>,
) -> usize {
    if area.width == 0 || area.height == 0 {
        return 0;
    }
    let end = match scroll.at {
        Some(at) => lines.partition_point(|(number, _)| *number <= at),
        None => lines.len(),
    };
    let below = lines.len() - end;
    let mut rows: Vec<Line> = Vec::new();
    for (_, line) in lines[..end].iter().rev() {
        let wrapped = wrap(line, area.width);
        for row in wrapped.into_iter().rev() {
            rows.push(row);
            if rows.len() >= usize::from(area.height) {
                break;
            }
        }
        if rows.len() >= usize::from(area.height) {
            break;
        }
    }
    let top = area.y + area.height - u16::try_from(rows.len()).unwrap_or(area.height);
    for (at, row) in rows.iter().rev().enumerate() {
        let y = top + u16::try_from(at).unwrap_or(0);
        draw_row(buf, (area.x, y, area.width), row, hits, seat);
    }
    below
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Line {
        vec![Piece::new(text, Style::new())]
    }

    fn rows(text: &str, width: u16) -> Vec<String> {
        wrap(&line(text), width)
            .iter()
            .map(|row| plain(row))
            .collect()
    }

    /// Lines break at the spaces between words; a word too wide is broken.
    #[test]
    fn lines_break_between_words() {
        assert_eq!(
            rows("a kobold growls at you", 10),
            ["a kobold", "growls at", "you"]
        );
        assert_eq!(rows("abcdefghijkl", 5), ["abcde", "fghij", "kl"]);
        assert_eq!(rows("", 5), [""]);
        assert_eq!(rows("ok", 10), ["ok"]);
    }

    /// A piece's style and link stay with its text across a break.
    #[test]
    fn a_link_stays_with_its_words_across_a_break() {
        let link = RunLink::Command {
            command: "look".to_owned(),
        };
        let pieces = vec![
            Piece::new("You see ", Style::new()),
            Piece::linked(
                "a long sword",
                Style::new().add_modifier(ratatui::style::Modifier::BOLD),
                Some(link.clone()),
            ),
        ];
        let wrapped = wrap(&pieces, 12);
        assert_eq!(wrapped.len(), 2);
        assert_eq!(wrapped[1][0].text, "long sword");
        assert_eq!(wrapped[1][0].link, Some(link));
    }

    /// Scrolled back the view is held; forward past the newest it follows.
    #[test]
    fn scrolling_holds_then_follows() {
        let mut scroll = Scroll::default();
        assert!(scroll.following());
        scroll.back(5, (10, 100));
        assert_eq!(scroll.at, Some(95));
        scroll.back(500, (10, 100));
        assert_eq!(scroll.at, Some(10), "no further than the oldest");
        scroll.forward(200, 100);
        assert!(scroll.following());
    }

    /// The newest lines fill the window from its foot; scrolled back, those
    /// below are counted, and links are kept where they are drawn.
    #[test]
    fn the_newest_lines_fill_from_the_foot() {
        let lines: Vec<(u64, Line)> = (0..5)
            .map(|n| {
                let mut pieces = line(&format!("line {n}"));
                pieces[0].link = Some(RunLink::Command {
                    command: format!("go {n}"),
                });
                (n, pieces)
            })
            .collect();
        let area = Rect::new(0, 0, 10, 3);
        let mut buf = Buffer::empty(area);
        let mut hits = Hits::default();
        let below = draw_lines(
            &mut buf,
            area,
            &lines,
            Scroll::default(),
            &mut hits,
            Some(1),
        );
        assert_eq!(below, 0);
        let row = |buf: &Buffer, y: u16| -> String {
            (0..10)
                .map(|x| buf[(x, y)].symbol().to_owned())
                .collect::<String>()
        };
        assert_eq!(row(&buf, 2).trim_end(), "line 4");
        assert_eq!(row(&buf, 0).trim_end(), "line 2");
        assert!(matches!(
            hits.at(0, 2),
            Some(Target::Link { seat: 1, link: RunLink::Command { command } }) if command == "go 4"
        ));
        let mut buf = Buffer::empty(area);
        let below = draw_lines(
            &mut buf,
            area,
            &lines,
            Scroll { at: Some(2) },
            &mut Hits::default(),
            Some(1),
        );
        assert_eq!(below, 2);
        assert_eq!(row(&buf, 2).trim_end(), "line 2");
    }
}
